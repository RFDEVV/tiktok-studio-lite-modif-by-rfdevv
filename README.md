# TikTok LIVE Studio Lite

![TikTok LIVE Studio Lite](assets/banner.jpg)

**[Download v1.6.5 Beta](https://github.com/hayzeedsukacuking/tiktok-studio-lite/releases/tag/v1.6.5)** · **[Download the stable Windows installer](https://github.com/hayzeedsukacuking/tiktok-studio-lite/releases/latest)** · [Panduan Bahasa Indonesia](docs/PANDUAN-ID.md) · [User guide](docs/USER_GUIDE.md) · [Changelog](CHANGELOG.md)

**[Join the ZeedHUB Discord community](https://discord.com/invite/ND4MjPhr93)** · **[Donate via SociaBuzz](https://sociabuzz.com/hayzeed/tribe)**

Studio Lite is an unofficial Windows 10 and 11 x64 app for streaming to TikTok and recording locally. Build a scene from a game, a camera and a browser overlay, mix your audio, then check the Program monitor before going live. TikTok determines whether your account can stream.

## Which version do I need?

| Version | What's available |
| --- | --- |
| [v1.6.4 installer](https://github.com/hayzeedsukacuking/tiktok-studio-lite/releases/tag/v1.6.4) | The latest stable release. Use it for the core studio features below, including Mobile Casting. For matching source, check out the [v1.6.4 tag](https://github.com/hayzeedsukacuking/tiktok-studio-lite/tree/v1.6.4). |
| [Public source on `main`](CHANGELOG.md#165-beta) | Includes the core studio and [development features](#public-development-features) such as account switching, highlight shortcuts and session log history. These changes are included in the v1.6.5 beta. |
| [Full v1.6.5 beta](#full-v165-beta-preview) | A separate test build. Double Layout, YouTube Double Stream, Multi-Guest, Goody Bag and the latest casting fixes are absent from the public source and the v1.6.4 installer. |

[Scenes](#scenes-and-canvas) · [Sources](#source-library) · [Audio](#audio-mixer) · [Chat and alerts](#live-feed-and-alerts) · [Extensions](#extension-hub) · [Recording](#streaming-and-recording) · [Shortcuts](#keyboard-shortcuts) · [Performance](#preview-and-performance) · [Build](#build-from-source)

> **Screenshot guide** · Expand a gallery and click any image for the full view. The new screenshots use the v1.6.5 beta in offline demo mode with sample devices, chat and session data. Some menus show beta features that are missing from v1.6.4. The workspace and older settings screenshots are labeled separately.

## Set up your first stream

1. Download `TikTok-LIVE-Studio-Lite-Setup.exe` and `SHA256SUMS.txt` from the same release. Compare the installer hash with the entry in the checksum file.
2. Close Studio Lite, run Setup and let Engine Setup finish. Lite uses the compatible TikTok LIVE Studio 1.41.2 runtime. The repository contains no TikTok runtime binaries.
3. Sign in, choose **Landscape** or **Portrait** in **Scenes**, then click **+** under **Sources**. Choose **Game Capture** for a game or **Window Capture** for a single app.
4. Check Desktop Audio and Mic/Aux in **Audio Mixer**. Make a short recording to check sound, cropping and overlay placement.
5. Open **Manage Broadcast**, set your title and category, then select **Start Streaming**.

![Studio Lite v1.6.3 showing the canvas, scene list, audio mixer and Live Feed](assets/screenshots/workspace-live-feed.png)

## Scenes and canvas

Use **Scenes** to save arrangements for gameplay, a starting screen or a break. Use **Sources** to choose what each scene contains.

- **Landscape and Portrait** keep separate scene lists, source positions and resolutions. They share the audio mixer. In the public build, choose one orientation before streaming or recording.
- **Studio Mode** lets you edit Preview while viewers continue to see Program. Click **Transition** when the next scene is ready. Choose Cut, Fade, Slide, Swipe or Fade to Color and adjust the duration.
- **Position and crop** with the canvas handles or enter the X, Y, width and height values. Drag a corner to resize proportionally, hold **Shift** to stretch or hold **Alt** while dragging an edge to crop. Use **Fit** to keep the full picture or **Fill** to cover the canvas. You can also center, stretch or flip a source.
- **Layer controls** let you reorder, hide, lock and duplicate sources. Group items to move them together. A nested scene lets you reuse one arrangement, such as a webcam and its border, in several scenes.
- **Visual filters** include Chroma Key, Color Correction, Sharpen, Rounded Corners, Border and Apply LUT. For a webcam with a green background, start with Chroma Key, then adjust color and framing.
- **Workspace controls** let you resize docks, hide panels and toggle the canvas grid. Use **Scale to Window** to see the whole frame or **Actual Size** to check text and edges.

<details>
<summary>See the canvas, layer controls and filters</summary>

| Studio Mode and transitions | Edit menu and layer controls |
| --- | --- |
| [![Studio Mode and transitions](assets/screenshots/features/studio.png)](assets/screenshots/features/studio.png) | [![Edit menu and layer controls](assets/screenshots/features/edit.png)](assets/screenshots/features/edit.png) |

| Transform and crop settings | Visual filters and color correction |
| --- | --- |
| [![Transform and crop settings](assets/screenshots/features/browser.png)](assets/screenshots/features/browser.png) | [![Visual filters and color correction](assets/screenshots/features/visual.png)](assets/screenshots/features/visual.png) |

</details>

### Import, export and backups

Open **Scenes > Import Scenes** to browse Studio Lite or OBS Studio JSON collections, Streamlabs Desktop JSON files and `.overlay` packages, or a Studio Lite `.ttls` bundle. Choose whether to add scenes or replace the current collection. Check device names and file paths after importing.

Under **Scenes > Export Scenes**, choose JSON for a settings backup on the same PC. Choose **Portable Bundle (.ttls)** to include local images, media and LUTs when moving to another PC. Keep exports private if your browser overlays contain personal URLs. [Scene backup guide](docs/USER_GUIDE.md#scene-backup-and-restore)

<details>
<summary>See how to move scenes between computers</summary>

| Import a collection | Export JSON or a portable bundle |
| --- | --- |
| [![Import a collection](assets/screenshots/features/import-scenes.png)](assets/screenshots/features/import-scenes.png) | [![Export JSON or a portable bundle](assets/screenshots/features/export-scenes.png)](assets/screenshots/features/export-scenes.png) |

</details>

## Source library

Click **+** under **Sources**, then open **Properties** to change the selected input.

| Source | What you can do |
| --- | --- |
| Game Capture | Capture a game and optionally add its sound to the mixer. Check the selected game again after a restart. |
| Window Capture | Share one application window while keeping other windows out of the scene. |
| Display Capture | Show an entire monitor and choose whether to include the cursor. Notifications on that display can appear on stream. |
| Camera / Video Capture Device | Select a webcam, capture card or compatible virtual camera. Choose a resolution and frame rate the device supports. |
| Mobile Cast | Mirror an Android phone or iPhone over USB or Wi-Fi. See [phone setup](#mobile-casting). |
| Browser Source | Add a transparent web overlay, alert service or media widget. Set the URL, dimensions and frame rate. Examples include Saweria, SociaBuzz and StreamElements. |
| Media Source | Play local video or audio. Adjust volume, looping and hardware decoding in Properties. |
| Image and Image Slideshow | Place a logo or background, or cycle through a set of images. |
| Text and Color Source | Add labels, titles, solid backgrounds or colored panels behind other layers. |
| Alert Box | Put selected TikTok events on the broadcast with a custom appearance and sound. |
| Viewer Wishes | Show a list of Gifts and count progress toward actions you choose. |
| Group and nested scene | Organize several layers or reuse a scene inside another one. |

For a gaming scene, put Game Capture at the bottom, place a camera above it and keep alerts at the top. Lock the game layer before resizing the camera. Record a few seconds to confirm that an alert appears above the game.

<details>
<summary>Browse all 15 source types</summary>

| Game Capture | Window Capture | Display Capture |
| --- | --- | --- |
| [![Game Capture](assets/screenshots/features/add-source.png)](assets/screenshots/features/add-source.png) | [![Window Capture](assets/screenshots/features/window-capture.png)](assets/screenshots/features/window-capture.png) | [![Display Capture](assets/screenshots/features/monitor.png)](assets/screenshots/features/monitor.png) |

| Camera and capture cards | Mobile Cast | Browser Source |
| --- | --- | --- |
| [![Camera and capture cards](assets/screenshots/features/camera.png)](assets/screenshots/features/camera.png) | [![Mobile Cast](assets/screenshots/features/phone.png)](assets/screenshots/features/phone.png) | [![Browser Source](assets/screenshots/features/browser.png)](assets/screenshots/features/browser.png) |

| Media Source | Image | Image Slideshow |
| --- | --- | --- |
| [![Media Source](assets/screenshots/features/media.png)](assets/screenshots/features/media.png) | [![Image](assets/screenshots/features/image.png)](assets/screenshots/features/image.png) | [![Image Slideshow](assets/screenshots/features/imageslideshow.png)](assets/screenshots/features/imageslideshow.png) |

| Text | Color Source | Alert Box |
| --- | --- | --- |
| [![Text](assets/screenshots/features/text.png)](assets/screenshots/features/text.png) | [![Color Source](assets/screenshots/features/color.png)](assets/screenshots/features/color.png) | [![Alert Box](assets/screenshots/features/alert.png)](assets/screenshots/features/alert.png) |

| Viewer Wishes | Group | Nested scene |
| --- | --- | --- |
| [![Viewer Wishes](assets/screenshots/features/viewer-wishes.png)](assets/screenshots/features/viewer-wishes.png) | [![Group](assets/screenshots/features/group.png)](assets/screenshots/features/group.png) | [![Nested scene](assets/screenshots/features/nestedscene.png)](assets/screenshots/features/nestedscene.png) |

</details>

## Audio mixer

**Desktop Audio** captures computer playback. **Mic/Aux** controls your microphone. **App Audio** isolates a selected application on supported Windows systems. Use the meters, mute buttons and faders to balance each channel.

- If you enable **Capture Game Audio** or **Capture Window Audio**, check whether Desktop Audio already includes that sound. Capturing it twice can cause an echo.
- Open **Advanced Audio Properties** to set monitoring, balance and sync offset. If a mono microphone only reaches one ear, enable **Downmix to Mono** and center the balance.
- Listen through headphones, then check a local recording. What you hear through monitoring can differ from what viewers hear.

<details>
<summary>See the mixer and audio routing</summary>

| Add an app, microphone or desktop channel | Monitoring, balance and sync offset |
| --- | --- |
| [![Add an app, microphone or desktop channel](assets/screenshots/features/add-audio.png)](assets/screenshots/features/add-audio.png) | [![Monitoring, balance and sync offset](assets/screenshots/features/advanced.png)](assets/screenshots/features/advanced.png) |

</details>

## Live Feed and alerts

**Live Feed** is the host's chat panel. It shows comments, avatars, follows, joins, likes, shares and Gifts. Send a reply from the panel, filter events or adjust the zoom. Pop it out, pin it above a game and adjust background transparency. If click-through is on, **Ctrl+Shift+L** unlocks the chat window.

**Alert Box** is a scene source. Choose which events viewers see, customize the card and sound, then trigger a test alert to check placement. Keep private host notices off any monitor you share through Display Capture.

**Custom CSS** in Live Feed supports selected styles for names, messages, avatars, cards and event accents. The native renderer accepts a subset of CSS. Use Browser Source for a complete web overlay.

<details>
<summary>Compare the host feed with on-stream alerts</summary>

| Live Feed filters and appearance | Alert events, sound and CSS preview |
| --- | --- |
| [![Live Feed filters and appearance](assets/screenshots/features/live-feed-gear.png)](assets/screenshots/features/live-feed-gear.png) | [![Alert events, sound and CSS preview](assets/screenshots/features/alert.png)](assets/screenshots/features/alert.png) |

</details>

## Extension Hub

Open **Tools > Extension Hub** while offline. Install the components you use and restart Lite when prompted. Both v1.6.4 and the public development build offer Mobile Casting and Viewer Wishes here. The development build also lets you install or remove camera and capture card support from this panel. Installing a component makes it available to the editor. Add its source to a scene when you want it on screen.

<details>
<summary>See the Extension Hub in the full beta</summary>

| Installed and optional components |
| --- |
| [![Installed and optional components](assets/screenshots/features/extension-hub.png)](assets/screenshots/features/extension-hub.png) |

</details>

### Mobile Casting

Mobile Casting is already available in v1.6.4. Add **Mobile Cast (iOS / Android)** to the active scene, keep the source visible and choose the connection in Properties.

| Connection | Setup |
| --- | --- |
| iPhone over Wi-Fi | Connect both devices to the same local network. Open **Control Center > Screen Mirroring** and select the receiver shown in Lite. AirPlay discovery may require Bonjour. |
| Android over Wi-Fi | Open the LIVE Studio casting option in TikTok and select the wireless receiver shown in Lite. |
| Wired USB | Unlock the phone and use a data cable. Approve the connection on the phone. If Android needs a driver, use **Install USB Driver (1x)** in Extension Hub. |

Keep one phone receiver active at a time. Check rotation and audio in a short recording before going live. [Connection troubleshooting](docs/USER_GUIDE.md#mobile-casting-optional)

<details>
<summary>Compare wireless and USB connections</summary>

| iPhone over AirPlay | Android over Wi-Fi |
| --- | --- |
| [![iPhone over AirPlay](assets/screenshots/features/phone.png)](assets/screenshots/features/phone.png) | [![Android over Wi-Fi](assets/screenshots/features/android.png)](assets/screenshots/features/android.png) |

| iPhone over USB | Android over USB |
| --- | --- |
| [![iPhone over USB](assets/screenshots/features/iosusb.png)](assets/screenshots/features/iosusb.png) | [![Android over USB](assets/screenshots/features/usb.png)](assets/screenshots/features/usb.png) |

</details>

### Viewer Wishes

Install the Gift catalog, then open **Tools > Viewer Wishes**. Select two to six Gifts and assign an action to each. For example, let viewers choose the next game challenge. Start a round during LIVE to count Gifts and combo increments. Use **Stop & reset** to end it.

<details>
<summary>See how to set up a Viewer Wishes round</summary>

| Assign viewer actions | Choose Gifts from the catalog |
| --- | --- |
| [![Assign viewer actions](assets/screenshots/features/viewer-wishes.png)](assets/screenshots/features/viewer-wishes.png) | [![Choose Gifts from the catalog](assets/screenshots/features/viewer-gifts.png)](assets/screenshots/features/viewer-gifts.png) |

</details>

## Streaming and recording

Sign in with a QR code, the browser login flow or a supported session import. TikTok LIVE access depends on the account. Direct TikTok sign-in does not require a separate stream key.

| Control | What it changes |
| --- | --- |
| Manage Broadcast | Edit the title, category and game tag. Check available Boost Cards before going live. |
| Settings > Video | Choose canvas dimensions and FPS. Check that the scene fits the selected orientation. |
| Settings > Output | Choose an available encoder and set video and audio bitrate. Hardware choices depend on your GPU, driver and runtime. |
| Adaptive settings | Adjust how Lite responds to changing connection conditions. Check outgoing bitrate, FPS and dropped frames in LIVE Diagnostics. |
| Start Recording | Save a local MP4, MKV or FLV file. Select a folder, format and recording bitrate in Output settings. |
| Tools > Start OBS Virtual Camera (Program) | Send Program video to a local app through the separately installed OBS Virtual Camera driver. Audio must be selected separately in the receiving app. |

**LIVE Summary** opens after a stream. Review session activity, search the chat transcript and use **Copy Summary** or **Copy Chat** to save the details you need.

**Settings > Hotkeys** lets you assign keys for streaming, recording, transitions, microphone and desktop mute, preview controls, source visibility, locking and editing. Check for conflicts with your game before going live.

<details>
<summary>View the broadcast, hotkey and chat settings screens from v1.6.3</summary>

| Manage Broadcast | Settings and hotkeys | Live Feed settings |
| --- | --- | --- |
| [![Broadcast setup](assets/screenshots/manage-broadcast.png)](assets/screenshots/manage-broadcast.png) | [![Keyboard shortcuts](assets/screenshots/settings-hotkeys.png)](assets/screenshots/settings-hotkeys.png) | [![Chat appearance](assets/screenshots/live-feed-settings.png)](assets/screenshots/live-feed-settings.png) |

</details>

<details>
<summary>See broadcast settings, recording and diagnostics</summary>

| Manage Broadcast | Boost Cards before sign-in |
| --- | --- |
| [![Manage Broadcast](assets/screenshots/features/manage-broadcast.png)](assets/screenshots/features/manage-broadcast.png) | [![Boost Cards before sign-in](assets/screenshots/features/boost.png)](assets/screenshots/features/boost.png) |

| Canvas resolution and FPS | Encoder, bitrate and recording folder |
| --- | --- |
| [![Canvas resolution and FPS](assets/screenshots/features/video.png)](assets/screenshots/features/video.png) | [![Encoder, bitrate and recording folder](assets/screenshots/features/output.png)](assets/screenshots/features/output.png) |

| Adaptive bitrate and frame rate | LIVE Diagnostics |
| --- | --- |
| [![Adaptive bitrate and frame rate](assets/screenshots/features/adaptive.png)](assets/screenshots/features/adaptive.png) | [![LIVE Diagnostics](assets/screenshots/features/live-diagnostics.png)](assets/screenshots/features/live-diagnostics.png) |

| Virtual Camera and other tools | Sample LIVE Summary |
| --- | --- |
| [![Virtual Camera and other tools](assets/screenshots/features/tools.png)](assets/screenshots/features/tools.png) | [![Sample LIVE Summary](assets/screenshots/features/live-summary.png)](assets/screenshots/features/live-summary.png) |

</details>

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| **1–9** | Switch scenes while the editor has focus. |
| **Arrow keys** | Nudge the selected layer. |
| **Shift + drag a handle** | Stretch a source freely. |
| **Alt + drag a handle** | Crop a source without changing the original file. |
| **Ctrl+Shift+L** | Unlock a click-through chat window. |
| **Ctrl+H** | Request a highlight during an eligible LIVE in the public development build. |

<details>
<summary>See shortcut settings and the highlight command</summary>

| Settings and hotkeys | Mark LIVE Highlight in Tools |
| --- | --- |
| [![Settings and hotkeys](assets/screenshots/features/hotkeys.png)](assets/screenshots/features/hotkeys.png) | [![Mark LIVE Highlight in Tools](assets/screenshots/features/tools.png)](assets/screenshots/features/tools.png) |

</details>

## Preview and performance

Choose a mode under **View** based on what you need to see while playing. Preview frame rate and outgoing stream frame rate are separate.

| Mode | When to use it |
| --- | --- |
| Normal preview | Check motion and fine details while arranging a scene. The editor targets the configured canvas rate up to 60 FPS, subject to source speed and system load. |
| Low Power Preview | Keep a live view while reducing editor work during a game. Lite can lower the preview resolution or refresh rate. |
| Eco Mode | Pause the editor preview while the current output continues. |
| Compatibility Preview (public development build) | Limit the editor to 8 FPS when investigating graphics stalls. |

Lite limits preview caches and reduces work for inactive browser overlays. Memory Guard can reduce preview detail when available RAM runs low. For useful comparisons, measure the editor, bridge, browser and media processes together. [Performance measurements](docs/PERFORMANCE.md) · [Troubleshooting](docs/TROUBLESHOOTING.md)

<details>
<summary>Find preview modes in the View menu</summary>

| Preview, Studio Mode, Low Power, Compatibility and Eco Mode |
| --- |
| [![Preview, Studio Mode, Low Power, Compatibility and Eco Mode](assets/screenshots/features/view.png)](assets/screenshots/features/view.png) |

</details>

## Public development features

These changes are in `main` and are newer than the v1.6.4 installer.

| Feature | How to use it |
| --- | --- |
| Switch Account | Stop streaming and recording. Open **Account** and click **+ Add account** or choose a saved login. Lite supports up to 12 profiles and shares scenes and settings across accounts. Expired sessions require another sign-in. |
| LIVE Highlight | After two minutes on air, press **Ctrl+H** or select **Tools > Mark LIVE Highlight**. Change the shortcut in **Settings > Hotkeys**. TikTok controls eligibility and processes the request. Check LIVE Center for the result. |
| Feed and alert presets | Start with **Comic Pop**, **Royal Gold** or **Signal HUD**. Adjust supported CSS variables and preview the result. [Preset files](crates/studio-app/src/obs_model/presets) |
| Audio filters | Use Noise Suppression and Noise Gate for background sound, Gain and Compressor for speech levels, a Limiter for peaks and the 3-Band Equalizer for tone. Microphones can also use Auto Gain and Echo Cancellation when supported. |
| CPU encoding | If **Use CPU H.264** appears under Output, select it while offline to test software encoding. Expect more CPU load. Switching encoders keeps the canvas size. |
| Scene and browser fixes | The editor restores layer transforms after transitions, matches Color Source selection bounds to the visible area and corrects scaling for small browser overlays. |
| LIVE Summary | Review Top Viewers and Top Gifters alongside the transcript when data is available. |
| Session logs | **Help > Open Error Log** opens the current file. **Help > Open Log Folder** shows up to 20 previous logs. After a freeze or restart, select the file covering the incident and remove personal details before sharing. |

<details>
<summary>See account switching, audio filters, CPU encoding and logs</summary>

| Add or switch accounts while offline | Microphone filters and noise suppression |
| --- | --- |
| [![Add or switch accounts while offline](assets/screenshots/features/account.png)](assets/screenshots/features/account.png) | [![Microphone filters and noise suppression](assets/screenshots/features/filters.png)](assets/screenshots/features/filters.png) |

| CPU H.264 option on supported setups | Current log and session history |
| --- | --- |
| [![CPU H.264 option on supported setups](assets/screenshots/features/output.png)](assets/screenshots/features/output.png) | [![Current log and session history](assets/screenshots/features/help.png)](assets/screenshots/features/help.png) |

| Browser dimensions and crop | Top viewers, gifters and chat history |
| --- | --- |
| [![Browser dimensions and crop](assets/screenshots/features/browser.png)](assets/screenshots/features/browser.png) | [![Top viewers, gifters and chat history](assets/screenshots/features/live-summary.png)](assets/screenshots/features/live-summary.png) |

</details>

**Gift alert presets**

| Comic Pop | Royal Gold | Signal HUD |
| --- | --- | --- |
| [![Comic Pop](assets/screenshots/features/comic-gift.png)](assets/screenshots/features/comic-gift.png) | [![Royal Gold](assets/screenshots/features/gold-gift.png)](assets/screenshots/features/gold-gift.png) | [![Signal HUD](assets/screenshots/features/cyber-gift.png)](assets/screenshots/features/cyber-gift.png) |

## Full v1.6.5 beta preview

The following features are being tested separately. They are **not available by compiling this repository or installing v1.6.4**. Download the Windows installer from the [v1.6.5 Beta release](https://github.com/hayzeedsukacuking/tiktok-studio-lite/releases/tag/v1.6.5). GitHub’s source archives contain the public edition only. TikTok controls account eligibility for Dual LIVE, Multi-Guest and Goody Bag.

| Feature | What the beta tests |
| --- | --- |
| Double Layout | Choose **Double Layout** in Scenes. Switch between **Edit 16:9** and **Edit 9:16** to arrange each canvas independently. On eligible accounts, Dual LIVE sends both orientations to TikTok. It requires two encoders and enough upload bandwidth for both streams. |
| YouTube Double Stream | Install the optional extension, choose which orientation to send to YouTube before starting and control the YouTube output separately. This sends video to a second platform. Double Layout controls the two TikTok orientations. |
| TikTok Multi-Guest | Use in-app TikTok invitations and join requests. An audio-only guest can appear as a guest card while Lite waits for video. Camera delivery still needs live verification for hosts and viewers. |
| Goody Bag | Eligible hosts can review participation rules, duration, winners and total coin cost before confirming a giveaway. The extension also shows history and results. |
| Mobile Casting fixes | The beta revises USB connection handling and latency settings. Direct phone audio aims to avoid duplicate sound when Desktop Audio is also enabled on supported systems. |

YouTube Double Stream, Multi-Guest and Goody Bag are optional extensions in the full beta. Double Layout is a mode in Scenes. Mobile Casting remains an existing feature.

<details>
<summary>Preview the full beta controls offline</summary>

| Double Layout and orientation tabs | YouTube output layout and encoder |
| --- | --- |
| [![Double Layout and orientation tabs](assets/screenshots/features/dual.png)](assets/screenshots/features/dual.png) | [![YouTube output layout and encoder](assets/screenshots/features/youtube.png)](assets/screenshots/features/youtube.png) |

| Multi-Guest requests before LIVE | Goody Bag before LIVE |
| --- | --- |
| [![Multi-Guest requests before LIVE](assets/screenshots/features/guests.png)](assets/screenshots/features/guests.png) | [![Goody Bag before LIVE](assets/screenshots/features/goody.png)](assets/screenshots/features/goody.png) |

| USB casting and latency controls | Phone audio routing and monitoring |
| --- | --- |
| [![USB casting and latency controls](assets/screenshots/features/usb.png)](assets/screenshots/features/usb.png) | [![Phone audio routing and monitoring](assets/screenshots/features/phone.png)](assets/screenshots/features/phone.png) |

</details>

## Build from source

Use Windows x64, Rust 1.88 with the MSVC build tools and Windows SDK, and Node.js 20 or newer with npm. From the repository root run

```powershell
.\scripts\build_setup.ps1
```

The installer is written to `target\release\TikTok-LIVE-Studio-Lite-Setup.exe`. See [Contributing](CONTRIBUTING.md) for tests and [Security](SECURITY.md) for private vulnerability reports.

## License

**[GPL-3.0-only](./LICENSE)** with preservation of legal notices and author attribution under GPL-3.0 Section 7(b) in **[NOTICE](./NOTICE)**. Copies and derivative works must keep `LICENSE` and `NOTICE` intact (and preserve the credit to `hayzeedsukacuking` and repository URL in any About/Legal screen they display), and comply with GPL-3.0 Sections 4–6. *(A link back to this repository in your project's README is appreciated as a courtesy, though not a license condition.)*

For an inventory of modules that reimplement TikTok LIVE Studio 1.41.2 protocols and behaviors for local interoperability, see **[docs/PROVENANCE.md](./docs/PROVENANCE.md)**.
