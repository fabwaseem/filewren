# Installing Filewren

Download from the [releases page](https://github.com/fabwaseem/filewren/releases/latest) only.

## Check the download

Every release has a file `SHA256SUMS.txt`. Work out the checksum of your download and compare it with the line for that file. If they differ, delete the download.

Windows, in PowerShell:

```powershell
Get-FileHash .\Filewren_0.1.0_x64-setup.exe
```

Linux:

```sh
sha256sum Filewren_0.1.0_amd64.AppImage
```

macOS:

```sh
shasum -a 256 Filewren_0.1.0_aarch64.dmg
```

This shows that the file arrived as published. It does not prove who made it; that would need a signature, and the files are not signed because certificates cost money every year.

## Windows

Windows 10 or 11, 64-bit.

1. Run the `x64-setup.exe`. It installs for your user account and does not need an administrator.
2. Windows may show **Windows protected your PC**. After checking the checksum, choose **More info**, then **Run anyway**.

The window uses Microsoft's WebView2, which Windows 11 and most Windows 10 computers already have. If it is missing, the installer downloads it from Microsoft.

## Linux

64-bit Intel or AMD, with WebKitGTK 4.1.

- **AppImage:** make it executable, then start it: `chmod +x Filewren_0.1.0_amd64.AppImage`
- **Debian, Ubuntu and relatives:** `sudo apt install ./Filewren_0.1.0_amd64.deb`
- **Fedora and relatives:** `sudo dnf install ./Filewren-0.1.0-1.x86_64.rpm`

GNOME shows tray icons only with an extension. Without one, start Filewren again to bring back a window that keeps working in the background.

## macOS

For Macs with Apple silicon. There is no build for Intel Macs yet.

1. Open the `.dmg` and drag Filewren to Applications.
2. The app is not notarised by Apple, so macOS refuses the first start. Open System Settings, Privacy & Security, scroll down, and choose **Open Anyway** beside the message about Filewren.

## Where it keeps things

| | Your papers | Filewren's own data |
|---|---|---|
| Windows | the folder you chose | `%LOCALAPPDATA%\com.filewren.desktop` |
| Linux | the folder you chose | `~/.local/share/com.filewren.desktop` |
| macOS | the folder you chose | `~/Library/Application Support/com.filewren.desktop` |

Settings, About shows the exact folder. Set `FILEWREN_DATA_DIR` to keep the data somewhere else.

## Removing it

Uninstall it as any other program. Your archive stays where it is and opens without Filewren. Delete the data folder above too if you want nothing left. If you had switched on **Keep working in the background**, switch it off first.
