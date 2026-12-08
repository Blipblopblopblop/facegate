# Hardware Support

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-HW-001 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

## 1. What "most devices" means

| Camera type | Typical machines | Support |
|---|---|---|
| IR + RGB "Windows Hello" module, emitter on by default | Many recent business laptops | Tier A/B, works out of the box |
| IR module, emitter off until a vendor UVC XU control is sent | Many consumer and business laptops | Tier A after `facegate emitter configure` (M1) |
| External Windows Hello webcams (USB) | Desktops | Tier A/B |
| RGB-only webcam | Most other laptops and webcams | Tier C, opt-in, weaker |
| MIPI/IPU6 cameras without IR | Some recent Intel laptops | Tier C when the libcamera/v4l2 loopback path works; IR not available |

## 2. Find your camera

```sh
facegate devices          # lists /dev/video*, IR guess, USB id
facegate doctor           # end-to-end health check
```

An IR camera usually appears as a second video node with "IR" or "Infrared"
in its name and delivers grayscale (`GREY`) frames.

## 3. Hardware database

`hardware/devices.toml` lists verified cameras and their emitter controls.
Entries come only from hardware reports (issue template **Hardware report**)
that maintainers have reproduced or that include enough detail to confirm.

### Schema

| Key | Type | Required | Meaning |
|---|---|---|---|
| `usb_id` | string `vvvv:pppp` | yes | USB vendor and product id |
| `name` | string | yes | Driver-reported camera name |
| `machines` | array of strings | yes | Machine models where it was verified |
| `ir` | bool | yes | Has an IR sensor |
| `emitter` | table `{unit, selector, control}` | no | XU control that turns the emitter on |
| `status` | `verified` · `partial` · `broken` | yes | Support level |
| `reported` | URL | yes | Issue with the original report |

## 4. Compatibility matrix (desktop integration, M3)

| Integration | Status |
|---|---|
| sudo / su | Module works; enrolment pending (M2) |
| polkit | Planned M3 |
| GDM | Planned M3 |
| SDDM | Planned M3 |
| LightDM | Planned M3 |
| swaylock / hyprlock | Planned M3 |
| KDE lock screen | Planned M3 |
