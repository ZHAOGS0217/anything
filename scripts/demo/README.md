# The demo video

`docs/demo.webp` at the top of the README, and `docs/demo.mp4`, the same in
full size, are made by what is in this folder. Nothing in the video is
drawn by hand: the pictures of the program are of the real program,
searching a home folder that is made for the purpose, and the times it
shows are the times it took. The one exception is the pointer, which
drags files out of the window, with the line it carries, and clicks in
the settings: on a screen that nobody sits at there is no pointer to
photograph. The drag itself is real; the files arrive in the folder of
the file manager beside the window, which is photographed before and
after. So are the clicks: the pictures before and after each are of
what it did.

## To make it again

1. **A home folder to search.** A few dozen documents written for the video
   (budgets, a project, a journey, a scanned letter, a photographed
   receipt) among forty thousand files of the kind a home folder fills up
   with. And, in a folder of its own, what a family keeps in a cloud
   drive: five hundred files, among them the papers of a dishwasher.

   ```sh
   python3 scripts/demo/make_corpus.py /home/demo --drive /home/demo-drive
   ```

   Needs `python-docx`, `python-pptx`, `openpyxl`, `reportlab` and `Pillow`,
   and LibreOffice for the older and the OpenDocument formats.

2. **The pictures on Linux.** The program runs on a screen of its own
   (Xvfb), is typed into, and photographed after every key. Three
   results are dragged into a folder of PCManFM, a file manager, beside
   the window.

   ```sh
   cargo build --release -p anything -p anything-cli
   scripts/demo/linux-shots.sh target/release /home/demo pictures/linux /home/demo-drive
   ```

   Needs `Xvfb`, Openbox, `xdotool`, ImageMagick, Tesseract and PCManFM.
   The time of the first search and the number of files are said again
   in large letters in the video (`callout` in `video/video.html`, and
   the words below it): they have to be what the picture `budget-6`
   shows.

   The last argument is the cloud drive. `rclone mount` makes it the
   folder `Drive` of the home folder for as long as the pictures are
   taken — a mount is what a cloud drive is on Linux, and its files
   count as kept online — so this needs `rclone` and FUSE (`fusermount3`)
   as well. The files of the drive are listed with the others from the
   start; in the last scene the setting that has them read is switched
   on, by clicks in the window. Without the argument that scene is left
   out, and the video is made without it.

3. **The pictures on a Mac.** `scripts/demo/mac-shots.sh` does the same on
   a Mac. The CI workflow runs it on GitHub's Macs when it is started by
   hand with **demo** ticked (Actions → CI → Run workflow); the pictures are
   then in the folder `demo` of the artifact `mac-macos-15-intel`, to be
   unpacked into `pictures/mac`. With them are `window.txt` and `dock.txt`,
   where the window and the icon in the Dock were, by which the video
   knows where to look. (The artifact `mac-macos-latest` has the same from
   a Mac with Apple's processor, whose screen on GitHub is a small one.)

4. **The video.** `video/video.html` is the video as a page: where
   everything is at which moment. `video/render.js` opens it in a browser,
   photographs it thirty times for every second and keeps the pictures in
   a master that loses nothing. From that, `ffmpeg` makes the video and
   `video/webp.py` the moving picture.

   ```sh
   node scripts/demo/video/render.js --linux pictures/linux --mac pictures/mac --out docs
   ```

   Needs Node with Playwright and its Chromium, the fonts Inter and Inter
   Display, `ffmpeg` with libx264, and Python with Pillow. With
   `--at 12.5,30` it writes pictures of those seconds instead, for looking
   at a change; with `--master film.mkv` it keeps the master, and uses one
   that is there, for trying other settings without photographing again
   (`--crf`, `--webpwidth`, `--webpquality`, `--webpfps`).

What the video says and when is at the top of the script in
`video/video.html`: the times of the scenes (`S`), what is typed (`reel`),
where the camera looks (`camera`), the words below (`captions`), the
frames around things (`marks`) and the keys that are pressed
(`presses`). The scenes from `S.rank` to `S.recent` show what version
0.4 added, and `S.cloud` what version 0.6 did. The icon in it is read
from `assets/logo.svg`.
