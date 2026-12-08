# Hardware Support

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-HW-001 | 1.2 | Approved | @Blipblopblopblop | 2026-12-09 |

## 1. What "most devices" means

| Camera type | Typical machines | Support |
|---|---|---|
| IR + RGB "Windows Hello" module, emitter on by default | Many recent business laptops | Tier A/B, works out of the box |
| IR module, emitter off until a vendor UVC XU control is sent | Many consumer and business laptops | Works after saving an emitter config (see §3) |
| External Windows Hello webcams (USB) | Desktops | Tier A/B |
| RGB-only webcam | Most other laptops and webcams | Tier C, opt-in, weaker |
| MIPI/IPU6 cameras without IR | Some recent Intel laptops | Tier C when the libcamera/v4l2 loopback path works; IR not available |

## 2. Verified machines

| Machine | Camera | IR node | Emitter control | Tier |
|---|---|---|---|---|
| Dell Latitude 3440 | Microdia `0c45:674c` Integrated_Webcam_FHD | `/dev/video2` (GREY 640×360) | unit 4, selector 6, `[1,3,2,0,0,0,0,0,0]` (default `[1,3,1,…]` leaves it off) | B (A once liveness lands) |

## 3. Find your camera

```sh
facegate devices                 # capture nodes, IR/RGB, USB id, formats
facegate emitter-probe /dev/video2   # extension-unit controls of the IR node
sudo facegate emitter-configure  # find the emitter control automatically and save it
facegate doctor                  # end-to-end health check
```

Cameras listed in the hardware database (§4) with status `verified` get their
emitter switched on automatically. For other cameras, sit in front of the
camera and run `sudo facegate emitter-configure`. It changes one byte of each
settable extension-unit control at a time (within the `min`..`max` the camera
reports), measures the image brightness, restores every control it tried, and
keeps the value that brightens the scene clearly (≥ 1.5× and ≥ +20 grey
levels). The result is saved as `/etc/facegate/emitters/<vendor>-<product>.toml`
and matched by USB id. Please send it as a **Hardware report** so it can be
added to the database.

If nothing is found, the emitter may need a multi-byte value: use
`facegate emitter-probe`, try values by hand with
`facegate emitter-apply <file.toml>`, and open a hardware report.

An IR camera usually appears as a second video node with "IR" or "Infrared"
in its name and delivers grayscale (`GREY`) frames.

## 4. Hardware database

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
| `reported` | URL or `maintainer-verified` | yes | Issue with the original report |

## 5. Compatibility matrix (desktop integration, M3)

| Integration | Status |
|---|---|
| sudo / su | PAM flow identical to the verified services (`facegate-pam enable sudo`); not yet tested interactively |
| Plasma Login Manager (Plasma 6.8+) | PAM stack verified with `pamtest`; press Enter with an empty password |
| SDDM | Same PAM flow as Plasma Login Manager (`facegate-pam enable sddm`); not yet tested on hardware |
| KDE lock screen (`kde`) | ✅ Verified on hardware: press Enter with an empty password |
| polkit | Planned M3 |
| GDM | Planned M3 |
| LightDM | Planned M3 |
| swaylock / hyprlock | Planned M3 |

**Keyring note:** a face login cannot unlock KWallet or GNOME Keyring, because they are encrypted with your password. You will be asked for it once after logging in, unless the wallet has no password.
