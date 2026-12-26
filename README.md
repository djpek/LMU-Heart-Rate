# LMU Heart Rate

Records your heart rate (from HypeRate) while you drive Le Mans Ultimate, and
gives you a report: your pulse drawn around the track map, the corners that get
it up, and every lap with its time and heart rate.

Rewritten in Rust. One file, nothing to install, no Python.

<p align="center">
  <img src="docs/heart-rate.png" width="400" alt="The window recording a demo drive">
  &nbsp;
  <img src="docs/report.png" width="400" alt="The report from a demo drive">
</p>

## Getting it

There's no ready-made download here yet, so it's built from source. You need
[Rust](https://rustup.rs), then:

```sh
sudo apt install build-essential
git clone https://github.com/djpek/LMU-Heart-Rate
cd LMU-Heart-Rate
cargo build --release
./target/release/lmu-heart-rate
```

## Running it

    ./target/release/lmu-heart-rate

1. Put your HypeRate ID and API key in Settings (the same ones the VRChat
   chatbox uses). They're picked up from the old version's config the first
   time, if it's still there.
2. Start HypeRate on your watch or phone.
3. Press **Start recording**, then get in the car. The map draws itself as
   you drive.
4. Press **Stop and make the report** when you're done. The report opens in
   your browser and is saved next to the session.

Sessions and reports live in `~/Documents/LMU heart rate/`. Earlier ones are
listed in the window; click "open report" to see one again.

`--demo` runs a pretend drive with a made-up heart rate so you can see the
whole thing without the game. **Demo report** in the window does the same for
the report alone.

## What the report shows

- Average, peak and lowest heart rate, your best lap, and your heart rate on it
- The track coloured by heart rate, cool to warm, with the hot spots ringed
- Hot spots: the places your pulse rises most above your own average
- Your heart rate through the whole session, with a mark at each lap
- Every lap: time, average, lowest and peak, with pit laps marked

Laps you spent in the pits or spun on are left out of the averages and the
map, so they don't skew the picture.

## Your data

Your HypeRate ID, API key, recordings and reports stay on your computer: the key in
the app's own settings folder, the rest in `~/Documents/LMU heart rate/`. None of it
is ever written into this folder.

## Settings

- **Watch delay**: watches take a few seconds to get the reading to HypeRate.
  The heart rate is shifted back by this much so it lands where you actually
  were. 7 s is typical; the old setting was 16 s.
- **Map detail**: how finely the track is chopped up. 50 m is a good default.
- **A file per session**: finish and start a new recording when practice
  turns into qualifying or the session restarts.
- **Keep recording between sessions**: when you leave a session its report is made,
  then it waits for the next one and carries on until you press Stop.
- **Start recording when it opens**: no need to press Start.

## If it stays on "Waiting for the game"

Run `./target/release/lmu-heart-rate --probe` while you're on track and open an
issue with what it prints. It shows what the game's API is answering.

## New since the Python version

- Live track map in the window, coloured as you drive
- Lap list in the window with the best lap marked
- Lowest and peak heart rate, and your heart rate on your best lap
- The report looks the same everywhere and needs no internet to open
- Settings in the window, including the API key hidden by default

## License

[Apache License 2.0](LICENSE): free to use, change and share, including commercially.
If you share LMU Heart Rate or something based on it, keep the license and the
[NOTICE](NOTICE) file, which credits Dj vrYT, and say which files you changed.
The SN Pro font is under the SIL Open Font License (`assets/OFL.txt`).
