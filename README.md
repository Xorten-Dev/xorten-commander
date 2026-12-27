![XORTEN COMMANDER, a free file manager for Windows](screenshots/cover.png)

# XORTEN COMMANDER

A free file manager for 64-bit Windows 10 and 11, written in Rust. A single portable exe, no installer. English and Russian. Released under 0BSD: do anything you like with it.

[Описание на русском](#по-русски)

![Retro 95](screenshots/retro.png)

## Features

- Two to four panes, in a row or in a square
- Archives: create and extract ZIP, 7z and TAR.GZ, extract RAR
- Edit text files right in the pane (Ctrl+E), with line numbers and search; encoding and line endings are kept
- View photos, Photoshop files, PDF, FB2, EPUB, DOCX and text in any pane, in a separate preview pane or full screen
- Search by name and inside files
- Favorites, a jump list of frequent folders on the taskbar, thumbnails even in the Recycle Bin
- Drives and system folders are protected from accidental moves and deletion
- The Windows right-click menu, with the program's own commands on top
- Four styles: Liquid Glass (dark and light), Retro 95, Retro 2000, Commander
- File lists in any installed font and size, with standard Windows (ClearType) text if you prefer it
- Can open Windows folders by default, including Win+E

| Liquid Glass, dark | Liquid Glass, light | Retro 2000 | Commander |
| --- | --- | --- | --- |
| ![Dark](screenshots/dark.png) | ![Light](screenshots/light.png) | ![Retro 2000](screenshots/retro2000.png) | ![Commander](screenshots/commander.png) |

The exe is not signed, so Windows may show a warning the first time you run it.

## Open Windows folders in XORTEN COMMANDER

Settings (F10) → Behavior → "Open Windows folders in XORTEN COMMANDER". It changes only the current user's registry and restores the previous values when you clear the box. Clear it before you delete the program. If the program is already gone, delete these registry values: the default value and the `XortenCommander` key in `HKCU\Software\Classes\Directory\shell` and `HKCU\Software\Classes\Drive\shell`, and the key `HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow`.

The same from a command line: `"XORTEN COMMANDER.exe" --default=on` or `--default=off`.

## Build

You need Rust 1.92 or newer and MinGW-w64 (gcc and windres).

    rustup target add x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

When building on Linux, run `. ./build.env` in this folder first. The `headers` folder is there because the unrar library includes header names with capital letters.

## Source layout

- `app.rs`: main window, keys, menus, dialogs, settings
- `pane.rs`: file list, address bar, search; `side.rs`: sidebar; `viewer.rs`: photo, PDF, book and text viewer
- `host.rs`: window and input; `raster.rs`: CPU drawing, no OpenGL or DirectX; `gfx.rs`: styles and icons; `glass.rs`: Liquid Glass
- `guard.rs`: rules that block dangerous actions on drives and system folders
- `psd.rs`: Photoshop previews
- `edit.rs`: text editor
- `ops.rs`: copy, move, delete, Recycle Bin, undo
- `arch.rs`: archives; `search.rs`: search; `docs.rs`: books and documents; `pdf.rs`: PDF
- `win.rs`: everything specific to Windows
- `selftest.rs`: run `"XORTEN COMMANDER.exe" --selftest folder`, results are in `selftest.txt`

Interface text sits next to the code as `tr!("русский", "English")`, and `tf!` does the same for `format!`.

Settings are stored in `%AppData%\XORTEN COMMANDER\settings.json`, errors in `errors.log` beside it.

## License

The program's code is [0BSD](LICENSE): use, change, share and sell it with no conditions and no attribution.

Third-party libraries keep their own licenses, collected in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). PDFium displays PDFs. RAR archives are extracted by UnRAR code (author: Alexander Roshal), which may not be used to make a RAR archiver. When you share the exe, the third-party license texts must stay available; they are built into the program under Settings → About.

## По-русски

Бесплатный файловый менеджер для Windows 10 и 11 (64-бит). Один файл, установка не нужна. Русский язык включается в настройках: F10 → Appearance → Language / Язык.

Умеет: от двух до четырёх окон, архивы ZIP, 7z, TAR.GZ и распаковку RAR, просмотр фото, PDF, книг и документов, поиск по содержимому, защиту дисков и системных папок от случайного переноса и удаления. Три стиля оформления, любой установленный шрифт и стандартное сглаживание Windows.

Чтобы папки Windows открывались в программе: Настройки → Поведение → «Открывать папки Windows в XORTEN COMMANDER». Перед удалением программы эту галочку нужно снять.

Код можно использовать, менять, распространять и продавать без условий. У чужих библиотек свои лицензии.
