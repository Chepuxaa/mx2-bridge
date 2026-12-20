<p align="center">
  <img src="docs/banner-black.png" width="100%" alt="MX2 Bridge">
</p>

<p align="center">
  <strong>Native Instruments Traktor MX2 &nbsp; × &nbsp; Algoriddim djay Pro</strong><br>
  Windows 11 x64 &nbsp; · &nbsp; Native HID &nbsp; · &nbsp; Windows MIDI Services &nbsp; · &nbsp; Rust
</p>

<p align="center">
  <a href="https://chepuxaa.github.io/mx2-bridge/"><strong>Website</strong></a> &nbsp; · &nbsp;
  <a href="https://github.com/Chepuxaa/mx2-bridge/releases/latest/download/MX2-Bridge-Setup.exe"><strong>Download Windows installer</strong></a> &nbsp; · &nbsp;
  <a href="https://github.com/Chepuxaa/mx2-bridge/releases">Release notes</a> &nbsp; · &nbsp;
  <a href="docs/Guide.en.md"><strong>English guide</strong></a> &nbsp; · &nbsp;
  <a href="docs/Guide.ru.md"><strong>Русское руководство</strong></a>
</p>

MX2 Bridge lets you mix in djay Pro with the MX2 in Native mode. Scratch on the jogs, browse your library and control two decks from the hardware. The bridge lives in the Windows tray. When you close djay it turns off the lights and releases the controller.

## Get connected

[Step-by-step setup with English translations of the Russian installer and tray menu](docs/Guide.en.md#first-connection)

You need **Windows 11 x64**, Windows MIDI Services with virtual loopback support, djay Pro for Windows and a Traktor MX2. Install the Native Instruments ASIO driver separately if you plan to use the controller's audio interface. The installer and tray menu are in Russian.

1. Open djay once, then close it. Close Traktor and any other software controlling the MX2. Connect the controller in **Native** mode.
2. Run [MX2-Bridge-Setup.exe](https://github.com/Chepuxaa/mx2-bridge/releases/latest/download/MX2-Bridge-Setup.exe). It installs for your Windows account, adds a startup entry and copies the MIDI mapping. Leave both optional settings unchecked to keep your current audio and OSC configuration.
3. Open djay. Under **Settings → MIDI Devices**, choose the **MX2 Bridge** port and the **MX2 Bridge** profile. If the mapping is missing, open the [profile](MX2%20Bridge.djayMidiMapping) in djay. The installer also saves a copy in `%LOCALAPPDATA%\Programs\MX2 Bridge`.
4. Check the tray icon. **Gold** means the bridge sees the controller, mapping and OSC. **Grey** means it is waiting. **Red** means you should check the connection, profile or lights. Hover for the current status.

| Optional setup | What it changes |
| --- | --- |
| ASIO | Routes main to MX2 outputs 1–2 and headphones to 3–4. Check **Settings → Audio Devices** before playing. |
| OSC | Enables local transmission to `127.0.0.1:10000` for channel meters and the end-of-track warning. Check **Settings → Advanced**. |

Setup backs up the djay preferences beside the original file before changing them. Updates keep your existing MX2 Bridge mapping and startup animation duration. Uninstalling leaves those files and any chosen djay settings in place.

## At the decks

Try the [interactive controller map](https://chepuxaa.github.io/mx2-bridge/#controller) and [lighting preview](https://chepuxaa.github.io/mx2-bridge/#lighting) in your browser. The [full control guide](docs/Guide.en.md) covers [track search and preview](docs/Guide.en.md#library-and-track-loading), [upper FX](docs/Guide.en.md#upper-fx-units), [Mixer FX](docs/Guide.en.md#mixer-fx), [headphone cueing](docs/Guide.en.md#main-headphones-and-mic) and [lighting](docs/Guide.en.md#startup-and-lighting).

| Control | Action | Second gesture |
| --- | --- | --- |
| Jog in TT mode | Touch the top to scratch, nudge the rim to bend | Hold SHIFT to seek |
| HOTCUES | Cues 1–8 | SHIFT + HOTCUES toggles 9–16. SHIFT + pad deletes a cue |
| STEMS | Neural Mix mute on top, solo below | Select four parts in djay |
| PATTERN | Sampler slots 1–8 on A, 9–16 on B | SHIFT + PATTERN opens the sampler and its volume control |
| FLUX LOOP | Hold a pad for a loop roll from 1/32 to 4 beats | Release to return to the playhead |
| MOVE | Beat Jump | SHIFT + turn sets jump size. Press to toggle a one-beat jump |
| LOOP | Turn for length, press to toggle the loop | Independent of MOVE |
| KEY LOCK | Toggle key lock | With lock on, hold and turn MOVE or LOOP to transpose |
| MST | Set sync master | MST + SYNC resets tempo |
| BROWSE | Turn to scroll. Press to focus tracks or load a stopped deck | SHIFT + press searches. SHIFT + turn scrolls playlists |

**Underlighting** stays blue at rest. A white trail follows scratches, green indicates a loop, and red indicates reverse. Blue flashes red in the last 30 seconds outside a loop. The CLIP lamp holds for 300 ms when either master meter reaches its maximum MIDI value. It cannot confirm analog clipping.

## Before a live set

- Enable protection against loading a playing deck in djay. Pressing BROWSE immediately after PLAY can send a load request before playback feedback arrives.
- After Windows sleep, check VIEW, one BROWSE step and audio. If controls respond twice or lights are missing, pause both decks and choose **Reconnect MX2** in the tray ([menu translation](docs/Guide.en.md#first-connection)). If necessary restart djay and recheck audio routing.
- If the track timer is missing, restart OSC or reload the track on a stopped deck. The bridge needs the duration message from djay.
- The installer is unsigned. Compare the SHA-256 checksum with the release asset before running it.

## Build from source

The bridge uses the Rust standard library and Windows APIs. HID input, jog events and MIDI share one ordered control loop. A separate worker writes the newest LED frame. Audio runs in djay. A measured 500 Hz HID report rate on the test controller describes input frequency, not audio latency.

Tested on Windows x64 with Rust 1.100.1, the **x86_64-pc-windows-gnu** toolchain and Inno Setup 6.7.3. Run these commands from the repository root with the GNU toolchain active.

```powershell
cargo test --locked --offline
cargo build --release --locked --offline --bin mx2-bridge
ISCC.exe installer\MX2.iss
```

The installer build uses the Windows .NET Framework C# compiler for the optional preferences helper. Find the installer in `target\installer`. Run `cargo test --locked --bin mx2-bridge -- --ignored` on an interactive Windows desktop to test the tray icon.

## Credits

The [MX2 Companion](https://github.com/Jean-Ceyrien/mx2-companion) project helped document the controller reports and Hot Cue colours. See [protocol references](docs/Guide.en.md#references). MX2 Bridge is an independent community project. Native Instruments and Algoriddim are unaffiliated with this release.
