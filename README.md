# Until Thaw

## Скачать

Установите Git, [Git LFS](https://git-lfs.com/) и [rustup](https://rust-lang.org/tools/install/).

```sh
git lfs install
git clone https://github.com/dydojopka/until-thaw.git
cd until-thaw
git lfs pull
```

Если проект уже клонирован, выполните `git lfs pull` из его корня, чтобы загрузить игровые ресурсы.

## Собрать

- Windows. Установите Visual Studio Build Tools с набором «Разработка классических приложений на C++» и Windows SDK. Используйте Developer PowerShell для x64 или x64 Native Tools Command Prompt.
- Linux. Установите C-компилятор и компоновщик. В Ubuntu они входят в `build-essential`, в Arch Linux — в `base-devel`.

Выполните сборку из корня проекта.

```sh
cargo build --release --locked
```

Версия Rust задана в `rust-toolchain.toml`.

## Запустить

Откройте терминал с поддержкой True Color и размером от 120 × 30 символов. Запустите игру из корня проекта.

```sh
cargo run --release --locked
```

Собранный файл можно запустить напрямую из корня проекта. В PowerShell используйте `.\target\release\until-thaw.exe`, в Linux — `./target/release/until-thaw`.
