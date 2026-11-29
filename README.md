# Until Thaw

Трёхмерный научно-фантастический психологический хоррор для системного терминала Windows и Linux. Игра задумана как сочетание симулятора, исследования и цветной ASCII-графики. Текущая версия выводит название проекта в терминал.

## Сборка и запуск

Установите Git и [rustup](https://rust-lang.org/tools/install/). Версия Rust и компоненты указаны в `rust-toolchain.toml`.

- На Windows установите Visual Studio Build Tools с компонентами MSVC C++ и Windows SDK. Для сборки откройте x64 Native Tools Command Prompt или x64 Developer PowerShell.
- На Linux установите C-компилятор и компоновщик. В Arch Linux они входят в `base-devel`, в Ubuntu — в `build-essential`.

В корне проекта выполните:

```sh
cargo build --locked
cargo run --locked
```

## Игровые ресурсы

Модели и бинарные ресурсы отслеживаются через [Git LFS](https://git-lfs.com/). Для работы с ними установите Git LFS. В клоне без собственного хука `pre-push` запустите `git lfs install --local`. Для загрузки ресурсов текущей версии используйте `git lfs pull`.

Готовые игровые модели размещайте в `assets/models/`. При добавлении нового бинарного формата сначала задайте правило LFS в `.gitattributes`. После `git add` проверьте файл командой `git lfs ls-files`.
