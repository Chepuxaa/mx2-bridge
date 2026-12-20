# MX2 Bridge 2.3.10

[Download the Windows installer](https://github.com/Chepuxaa/mx2-bridge/releases/latest/download/MX2-Bridge-Setup.exe) · [Russian guide](Guide.ru.md) · [Project home](../README.md)

MX2 Bridge connects the Traktor MX2 in Native mode to djay Pro on Windows 11 x64. Choose **MX2 Bridge** as both the MIDI device and the mapping in djay. Leave **MX2 Engine** alone. The bridge uses that internal port for MIDI 1.0 messages carried in Universal MIDI Packets (UMP). The physical Traktor MX2 MIDI port needs no mapping for this setup.

[First connection](#first-connection) · [Library](#library-and-track-loading) · [Pads](#hot-cues-116) · [Mixer FX](#mixer-fx) · [Loops](#loop-and-move) · [Troubleshooting](#sleep-and-usb) · [Build](#build-and-test)

## First connection

You need Windows MIDI Services with virtual loopback support, djay Pro for Windows and a Traktor MX2. Install the Native Instruments Traktor MX2 ASIO driver separately if you use the controller for audio. The installer and tray menu are in Russian.

1. Open djay once so it creates its preferences. Close djay, Traktor and other apps using the controller. Connect the MX2 in **Native** mode.
2. Download **MX2-Bridge-Setup.exe** and **SHA256SUMS.txt** from the [same release](https://github.com/Chepuxaa/mx2-bridge/releases/latest). The installer is unsigned. In PowerShell, run `Get-FileHash .\MX2-Bridge-Setup.exe` in your download folder and compare the SHA-256 value with the one in the text file.
3. Run the installer. Click **Далее** (Next). Leave both boxes unchecked to keep your current settings, or choose either option below. Click **Установить** (Install), then **Завершить** (Finish). Setup adds the bridge to your Start menu and Windows startup. A normal installation starts it in the tray. After a silent install, open MX2 Bridge from Start.
4. Open djay and go to **Settings → MIDI Devices → MX2 Bridge → Configure**. Select the **MX2 Bridge** mapping. Setup copies `MX2 Bridge.djayMidiMapping` to **Music → djay → MIDI Mappings**. If the mapping is missing, open the copy in `%LOCALAPPDATA%\Programs\MX2 Bridge` and confirm the import.
5. Check the tray icon. **Gold** means the controller, profile and OSC are connected. **Grey** means the bridge is waiting, including when OSC is off. **Red** signals a connection, profile or lighting problem. Hover for status. Either mouse button opens the menu. **Переподключить MX2** means Reconnect MX2 and **Выход** means Exit. Starting a second copy opens no window.

| Setup option | What it changes | Where to check |
| --- | --- | --- |
| ASIO Traktor MX2 | Main output on channels 1–2 and headphones on 3–4 | Settings → Audio Devices |
| OSC | Sends channel meters and track timing to `127.0.0.1:10000` | Settings → Advanced |

Before your first mix, turn the volume down, press VIEW twice and turn BROWSE one click. The selection should move one row. Load a track on a stopped deck and check the main and headphone outputs separately. If a track was already loaded when OSC started, use **Stop**, then **Start** in the OSC section to refresh timing.

## Updates and removal

Close djay, exit the bridge from the tray and run the installer over the existing installation. Setup keeps your mapping in Music and your animation duration. Both optional settings start unchecked each time. If you select one, setup saves a backup beside the djay preferences file with a name ending in `.mx2-*.bak`.

To uninstall, open **Windows Settings → Apps → Installed apps → MX2 Bridge**. The mapping in Music, `startup-ms.txt` and any djay settings you selected remain in place. Setup includes neither djay nor the audio driver.

## Sleep and USB

After Windows wakes, check **VIEW**, one **BROWSE** click and audio before playing a set. MIDI and audio can recover separately.

- **USB disconnected.** The bridge releases held commands, keeps the MIDI port and OSC receiver active and retries the controller connection. Reconnect the cable and wait for the control lights.
- **Sleep and wake.** The bridge releases buttons and turns off the lights before sleep. On wake it restarts its background process and reopens the MIDI port. The tray icon may disappear briefly. If djay stayed open, the bridge waits up to four seconds for a response and retries up to twice if djay stays silent.
- **Double scrolling or missing lights.** Stop both decks and select **Переподключить MX2** (Reconnect MX2) from the tray. This recreates the MIDI port. If needed, restart djay. For missing audio, check **Audio Devices** and the ASIO outputs separately.
- **Missing end warning.** Restart OSC or reload the track on a stopped deck. The bridge needs the duration message again.

## Startup and lighting

With djay closed, the bridge keeps its MIDI port available and leaves the controller free. Closing djay turns off the lights and releases HID and OSC. Minimising djay keeps everything connected. Avoid running another LED utility at the same time.

After djay confirms both decks are stopped, the controller shows a blue wave under the case, a white sweep across the pads, a rise and fall on both meters and a fade into the live button colours. The installed default is **2.3 seconds**. The controls work immediately. Playback, audio activity, jog contact or movement, and commands from the controller can skip or interrupt the sequence.

If djay starts slowly, normal lighting appears after 12 seconds. The bridge waits up to 45 seconds from connection for both decks to report a stop. The sequence can start once during that window if the controller stays idle.

To replay the sequence, stop both decks, release the buttons and jogs and choose **Переподключить MX2** in the tray. To change its duration, put one number from `1200` to `6000` in `%LOCALAPPDATA%\Programs\MX2 Bridge\startup-ms.txt`. The bridge reads milliseconds at the next connection. A missing or invalid file uses 2700 ms.

A separate worker sends the most recent LED frame. If a USB write stalls, the control loop can keep reading buttons, jogs and faders. The worker retries the lighting output after a write error. Check the tray for status.

## Jogs and mixer

| Control | Action |
| --- | --- |
| TT | Both decks start here. Touch the top to scratch, release to let go, or nudge the rim to bend pitch. |
| JOG | Use the whole wheel to bend pitch. |
| SHIFT + jog | Seek through the track on that deck. Start with a small movement. |
| TEMPO | The physical direction matches the on-screen slider with djay’s inverted scale enabled. Centre is 0%. Move through the current on-screen position to pick up the control after loading. |
| GAIN, HIGH, MID, LOW | Adjust channel gain and the three EQ bands. They stay on the standard EQ while Neural Mix is open. |

**STEMS** lights yellow and brightens when selected. Choose four parts in [Neural Mix](https://help.algoriddim.com/user-manual/djay-pro-windows/neural-mix/toolbar). From left to right the columns are drums, bass, harmonic and vocals. The top row toggles **Mute**, the bottom row toggles **Solo**. Press an active pad again to undo it. Brightness follows the command. Each deck has its own layer. Your track and djay licence must support Neural Mix.

The nine bars on each side show pre-fader level via local UDP port 10000. The OSC addresses are `/djay/mixer/turntable1/meter` and `/djay/mixer/turntable2/meter`. Thresholds in dB are −48, −30, −21, −15, −12, −9, −6, −3 and 0. The meters rise quickly, decay smoothly and go dark after 450 ms without data.

## FLUX LOOP

Press **FLUX LOOP** to open the orange Loop Roll pads on that deck. Hold a pad to repeat a section. Release to return to the position the track would have reached. Lengths are in beats.

| Row | Left | Second | Third | Right |
| --- | --- | --- | --- | --- |
| Top | 1/32 | 1/16 | 1/8 | 1/4 |
| Bottom | 1/2 | 1 | 2 | 4 |

Another pad ends the previous roll on that deck. Switching to HOTCUES, STEMS or PATTERN also releases it. SHIFT + FLUX LOOP is unassigned. LOOP and FLX still work independently.

## PATTERN PLAYER

Press **PATTERN** on either deck to select the sampler there. Deck A plays slots **1–8** and B plays **9–16**. Pads are turquoise, turn white when pressed and brighten during playback. Each sample follows its trigger mode in djay.

**SHIFT + PATTERN** toggles the shared Sampler panel without changing the pad layer. If samples overpower the track, lower **Volume** on this panel. HOTCUES and STEMS restore their own layer on that side. Changing layers releases the previous pad command. SHIFT + pad in Sampler mode leaves Hot Cues intact.

## Hot Cues 1–16

Press **HOTCUES** for cues 1–8. **SHIFT + HOTCUES** toggles banks on that deck. From another pad layer it opens 9–16. The HOTCUES button is blue for the first bank and purple for the second. Pads address the selected bank even if djay shows a different page.

Release SHIFT after switching banks. Press an empty pad to set a cue or a lit one to jump to it. Hold SHIFT and press a lit pad to delete that cue. Each bank gets its colours from djay. Cues glow dimly at rest and brighten while held. Empty pads stay dark. If a cue jumps back on release during playback, check **FLX**.

## Underlighting

Both strips rest on blue. A white trail follows scratches, green waves mirror each other during LOOP and red shows REV. In the last 30 seconds of playback, all six LEDs on that side flash red for 350 ms every second. Pause and loops suppress the warning. REV takes priority.

Start the bridge before loading tracks and enable OSC at `127.0.0.1:10000`. The timer uses `song/duration` and `playback/time`. Changing playback speed changes how quickly the countdown progresses.

## MST and SYNC

Tap **MST** to select the sync master. Its dim blue light brightens when djay confirms the selection. Both stay dim when djay reports no master. SYNC also uses blue feedback.

Press **MST + SYNC** on the same deck in either order to reset tempo to 0%. The second press triggers the reset. Release both before the next gesture. A single MST or SYNC triggers on release.

## KEY LOCK

Tap and release **KEY LOCK**. Blue means key lock is on. While enabled, hold KEY LOCK and turn MOVE or LOOP on the same deck to transpose by one semitone per click. Press either encoder while holding KEY LOCK to reset the key. These gestures leave the lock and loop unchanged. They have no effect when key lock is off.

## Upper FX units

The left unit starts on deck A and the right unit on B.

| Control | Action | With SHIFT on the unit side |
| --- | --- | --- |
| Button 1 | FX KILL saves the active slots and disables them. Press again to restore them. | Disable active slots and clear the saved selection |
| Knob 1 | Adjust Dry/Wet for all three slots | |
| Buttons 2, 3, 4 | Toggle slots 1, 2, 3 respectively | Select the next effect in that slot |
| Knobs 2, 3, 4 | Adjust the parameter for the matching slot | |

Button 1 glows **orange** while any slot is active and **red** when the saved selection is ready to restore. When unlit with no selection it does nothing. Enabling another slot manually cancels the restore. The bridge remembers slot numbers per deck until restart. It does not store effect choices or knob positions.

Press a channel’s left arrow to assign the left unit to that channel, or its right arrow for the right unit. Each unit addresses one deck at a time. Reassignment changes which deck you control. Audio and effects stay on their original decks, so check for active effects first.

## MAIN, headphones and MIC

**MAIN** controls the djay master level. **MIX** blends headphone cue and master, and **VOL** adjusts headphone level. Start low. Move each knob through the current djay level to pick it up.

The headphone buttons on A and B toggle cue monitoring. Automatic cue selection stays under djay’s control. **MIC** toggles the input selected in djay. Check the input and turn down the rear MIC VOL before enabling it. The MIC button changes from dim white to bright white when djay confirms it. The running bridge leaves audio devices and routing to djay.

## Library and track loading

**Enable protection against loading a playing deck in djay.** If you press BROWSE immediately after PLAY, the bridge can still see the previous stopped state and send a load request. Both sides share one library selection. The left encoder loads A and the right encoder loads B.

| Control | Normal | With SHIFT on the same side |
| --- | --- | --- |
| Turn BROWSE | Scroll the current list | Scroll playlists, then release SHIFT to return to tracks |
| Press BROWSE | On a stopped deck, load the selected track. During playback, focus the track list. | Open track search |
| FAV | Search playlists | Go back |
| PREP star | Add or remove the selected item from the queue | Open the queue |
| PREVIEW | Toggle preview | Same action |
| VIEW | Show or hide the library | Focus the track list |

**Find a track.** Hold SHIFT, press and release BROWSE, then release SHIFT. Type on the keyboard. Press SHIFT + VIEW to focus the results, turn BROWSE to select a track and press the encoder on the intended stopped deck.

When djay reports that the sources pane has focus, the first press moves to tracks even on a stopped deck. Without confirmation that the deck is stopped, the bridge withholds the load command. Check [djay’s loading settings](https://help.algoriddim.com/user-manual/djay-pro-windows/mixing/mixing-basics/loading-tracks) for protection and autoplay.

**Seek in preview.** Tap PREVIEW to start, then hold PREVIEW and turn BROWSE on that side. Releasing after a turn keeps preview playing. Select the preview output in djay.

## Mixer FX

| Selector | Colour | Effect |
| --- | --- | --- |
| 1 | Red | Reverb FX |
| 2 | Green | Gate FX |
| 3 | Blue | Alarm |
| 4 | Yellow | Reverb |
| FILTER | Orange | Standard filter |

Tap a selector to assign it to **both decks**. For **one deck**, hold the selector, press FX below that channel’s knob and release. This preserves the channel’s FX on/off state. Two lit selectors indicate different assignments.

Press FX alone to toggle the FX Filter on that channel. Turn the matching knob to adjust it. The standard filter can work while FX Filter is off.

## LOOP and MOVE

The right encoder of the pair is labelled LOOP or SIZE. It always controls the loop. Use **SHIFT + MOVE** on the desired deck to adjust [Beat Jump](https://help.algoriddim.com/user-manual/djay-pro-windows/performance-tools/tools-bar/beat-jump) independently.

| Control | Turn | Press |
| --- | --- | --- |
| LOOP with or without SHIFT | Change the length of the current or next loop | Toggle the loop |
| MOVE | Jump forward or back by the selected interval | Toggle between one beat and the previous numeric step |
| SHIFT + MOVE | Change the jump interval without jumping | Set the step to one beat |

If no previous numeric step is known, the bridge uses four beats. Pressing MOVE changes the step without jumping. If djay already shows **Loop Size** as the jump interval, press SHIFT + MOVE to return to an independent one-beat step.

## REV and FLX

1. Hold red **REV** for a beat or two during playback. Censor plays the track backwards while held. Release to return to the point normal playback would have reached. FLX can stay off. SHIFT does not latch reverse.
2. Tap turquoise **FLX** for [Slip Mode](https://help.algoriddim.com/user-manual/djay-pro-windows/performance-tools/tools-bar/slip-mode) on that deck. Try a short scratch in TT mode, then release. The track catches up with the background timeline. Tap FLX again to disable it. Loading a new track also resets Slip. The light follows djay.
3. Check both decks separately. Holding REV on one side leaves the other side playing in its original direction.

## CLIP below MAIN

The red lamp lights for 300 ms after the most recent full-scale reading of **127** on either master meter. This indicates the top MIDI reading. The actual dB threshold, limiter state and distortion at the physical output cannot be determined from those values. To test the light without raising the volume, exit the bridge and start `MX2-Bridge.exe --test-clip`. The test lasts 850 ms.

The mapping uses `mixer.masterLeftMeter` and `mixer.masterRightMeter` on zero-based MIDI channel 0, CC64 and CC65. CLIP works independently of OSC. The two nine-segment channel meters use pre-fader OSC values. On a silent first connection, allow time for a master meter update. Automatic peak indication stays off without meter data.

## Build and test

Tested on Windows x64 with Rust 1.100.1, Cargo, the `x86_64-pc-windows-gnu` toolchain and Inno Setup 6.7.3. The bridge uses the Rust standard library and Windows APIs. `build.rs` uses the toolchain’s `rust-lld` to create two Windows import libraries. The installer uses `%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe` to compile `DjaySettings.cs`.

Run these from the project root with the GNU toolchain active. The tray test needs an interactive Windows desktop. The MIDI check uses a separate pair of virtual ports.

```powershell
cargo test --locked --offline
cargo test --locked --offline --bin mx2-bridge -- --ignored
cargo build --release --locked --offline --bin mx2-bridge
cargo run --release --locked --offline --bin midi-check
ISCC.exe installer\MX2.iss
```

Look in `target\installer` for the installer. To build a test package, run `ISCC.exe /DTestBuild installer\MX2.iss`. The test package uses separate registration, a separate mapping and `test-djay.plist` in the test directory.

For diagnostics, exit the running bridge and start `MX2-Bridge.exe --report "C:\patheport.txt"` with a writable path. It overwrites the file with the latest snapshot. Logging is off by default.

## References

The [MX2 Companion](https://github.com/Jean-Ceyrien/mx2-companion) project documents [Hot Cue Sync](https://github.com/Jean-Ceyrien/mx2-companion/blob/main/source/distribution/docs/HOT-CUE-SYNC.md), [colour matching](https://github.com/Jean-Ceyrien/mx2-companion/blob/main/source/distribution/docs/HOT-CUE-COLORS.md) and the [native LED protocol](https://github.com/Jean-Ceyrien/mx2-companion/blob/main/source/tools/mx2_native.py). Pads show the nearest available colour. Red and pink-red share a setting, as do turquoise and cyan.

The [input decoder](https://github.com/Jean-Ceyrien/mx2-companion/blob/main/source/tools/decode_mx2.py) and [Windows transport](https://github.com/Jean-Ceyrien/mx2-companion/blob/main/source/tools/mx2_portable_transport.py) helped verify the input report format. MX2 Bridge is an independent community project.
