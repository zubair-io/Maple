# Editor layout fixture

`rgb-gradient.png` is a generated 512 × 384 RGB image for layout, edit, zoom, undo, and crop interaction tests. It contains no camera data: `R = floor(x × 255 / 511)`, `G = floor(y × 255 / 383)`, and `B = 64`. Rows use PNG filter 0 with lossless zlib compression.

Apple ImageIO reads its native extent, allowing the same live canvas and editor controls to run in clean checkouts. Camera RAW rendering remains covered by the separate RAW harness and real-photo interaction checks.

`movie.mp4` is a made-up two-second clip, a flat color with one box. It came from:

```bash
ffmpeg -f lavfi -i "color=c=0xd010d0:s=640x360:r=10:d=2,drawbox=x=0:y=150:w=80:h=60:color=0x00c8c8:t=fill" \
  -c:v libx264 -pix_fmt yuv420p -preset veryslow -crf 30 -movflags +faststart movie.mp4
```
