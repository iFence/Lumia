use std::{
    collections::HashMap,
    mem,
    sync::{LazyLock, Mutex},
    time::Duration,
};

use anyhow::anyhow;
use futures::{future::BoxFuture, AsyncReadExt as _, FutureExt as _, TryStreamExt as _};
use http_client::{http, AsyncBody, HttpClient, Inner, RedirectPolicy, RequestTimeout, Url};
use reqwest::redirect;
use tokio::runtime::{Builder, Handle, Runtime};

static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("failed to initialize the Lumia HTTP runtime")
});

/// Reqwest-backed adapter for GPUI's `HttpClient`.
///
/// Official GPUI ships the HTTP interface but no reqwest client crate. Keeping
/// the adapter here avoids depending on an incompatible `gpui-pre` snapshot.
pub(crate) struct ReqwestClient {
    clients: Mutex<HashMap<RedirectMode, reqwest::Client>>,
    handle: Handle,
    user_agent: http::HeaderValue,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum RedirectMode {
    Default,
    None,
    Limited(u32),
}

impl ReqwestClient {
    pub(crate) fn user_agent(agent: &str) -> anyhow::Result<Self> {
        let user_agent = http::HeaderValue::from_str(agent)?;
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::USER_AGENT, user_agent.clone());

        Ok(Self {
            clients: Mutex::new(HashMap::new()),
            handle: RUNTIME.handle().clone(),
            user_agent,
        })
    }

    fn client_for(&self, mode: RedirectMode) -> anyhow::Result<reqwest::Client> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| anyhow!("Lumia HTTP client registry lock was poisoned"))?;
        if let Some(client) = clients.get(&mode) {
            return Ok(client.clone());
        }

        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::USER_AGENT, self.user_agent.clone());
        let redirect = match mode {
            RedirectMode::Default => redirect::Policy::default(),
            RedirectMode::None => redirect::Policy::none(),
            RedirectMode::Limited(limit) => redirect::Policy::limited(limit as usize),
        };
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(30))
            .http2_keep_alive_interval(Duration::from_secs(15))
            .http2_keep_alive_timeout(Duration::from_secs(10))
            .http2_keep_alive_while_idle(true)
            .redirect(redirect)
            .default_headers(headers)
            .build()?;
        clients.insert(mode, client.clone());
        Ok(client)
    }
}

struct AbortOnDrop(Option<tokio::task::AbortHandle>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.abort();
        }
    }
}

impl HttpClient for ReqwestClient {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: http::Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<http::Response<AsyncBody>>> {
        let (parts, body) = request.into_parts();
        let redirect_mode = match parts.extensions.get::<RedirectPolicy>() {
            None => RedirectMode::Default,
            Some(RedirectPolicy::NoFollow) => RedirectMode::None,
            Some(RedirectPolicy::FollowLimit(limit)) => RedirectMode::Limited(*limit),
            Some(RedirectPolicy::FollowAll) => RedirectMode::Limited(100),
        };
        let client = match self.client_for(redirect_mode) {
            Ok(client) => client,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let mut request = client
            .request(parts.method, parts.uri.to_string())
            .headers(parts.headers);

        if let Some(timeout) = parts.extensions.get::<RequestTimeout>() {
            request = request.timeout(timeout.0);
        }

        let handle = self.handle.clone();
        async move {
            let body = match body.0 {
                Inner::Empty => reqwest::Body::default(),
                Inner::Bytes(cursor) => reqwest::Body::from(cursor.into_inner()),
                Inner::AsyncReader(reader) => {
                    let chunks = futures::stream::unfold(
                        (Some(reader), vec![0u8; 8192]),
                        |(reader, mut buffer)| async move {
                            let mut reader = reader?;
                            match reader.read(&mut buffer).await {
                                Ok(0) => None,
                                Ok(read) => Some((
                                    Ok::<_, std::io::Error>(buffer[..read].to_vec()),
                                    (Some(reader), buffer),
                                )),
                                Err(error) => Some((Err(error), (None, buffer))),
                            }
                        },
                    );
                    reqwest::Body::wrap_stream(chunks)
                }
            };
            let request = request.body(body);

            let task = handle.spawn(request.send());
            let _abort_on_drop = AbortOnDrop(Some(task.abort_handle()));
            let mut response = task.await??;

            let headers = mem::take(response.headers_mut());
            let status = response.status().as_u16();
            let version = response.version();
            let mut builder = http::Response::builder().status(status).version(version);
            *builder
                .headers_mut()
                .ok_or_else(|| anyhow!("failed to build HTTP response"))? = headers;

            let stream = response
                .bytes_stream()
                .map_err(futures::io::Error::other)
                .into_async_read();
            builder
                .body(AsyncBody::from_reader(stream))
                .map_err(Into::into)
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read as _, Write as _},
        net::TcpListener,
        thread,
    };

    use futures::AsyncReadExt as _;
    use http_client::{AsyncBody, HttpClient as _};

    use super::ReqwestClient;

    #[test]
    fn sends_user_agent_and_reads_response_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                assert_ne!(read, 0, "client closed before sending request headers");
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
            assert!(request.contains("user-agent: lumia-test"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nbody")
                .unwrap();
        });

        let client = ReqwestClient::user_agent("Lumia-test").unwrap();
        let response = futures::executor::block_on(client.get(
            &format!("http://{address}/"),
            AsyncBody::from(()),
            true,
        ))
        .unwrap();
        assert_eq!(response.status(), 200);

        let mut body = Vec::new();
        futures::executor::block_on(response.into_body().read_to_end(&mut body)).unwrap();
        assert_eq!(body, b"body");
        server.join().unwrap();
    }
}
