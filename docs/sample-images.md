# Local viewer sample set

For manual performance testing on Windows, five public Unsplash photographs
were downloaded outside the repository into the system Pictures folder. On the
current test machine that resolved to:

```text
%USERPROFILE%\Pictures\Lumia-Samples
```

The files are not committed or included in release artifacts. They were
requested with Unsplash's image resizing endpoint at widths between 2800 and
4200 pixels and JPEG quality 90-92:

- `unsplash-architecture.jpg`: <https://images.unsplash.com/photo-1487958449943-2429e8be8625>
- `unsplash-city.jpg`: <https://images.unsplash.com/photo-1519501025264-65ba15a82390>
- `unsplash-forest.jpg`: <https://images.unsplash.com/photo-1441974231531-c6227db76b6e>
- `unsplash-lake.jpg`: <https://images.unsplash.com/photo-1470770841072-f978cf4d019e>
- `unsplash-mountain-lake.jpg`: <https://images.unsplash.com/photo-1501785888041-af3ef285b470>
- `unsplash-forest.png`: PNG rendition of the forest photo
- `unsplash-architecture.webp`: WebP rendition of the architecture photo

The images are subject to the [Unsplash License](https://unsplash.com/license)
and remain the work of their respective photographers. This small set is for
smoke testing; use a folder of at least 100 owned images for long-browse
baseline comparisons.
