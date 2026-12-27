# Чужой код внутри CryptoX

[Лицензия CryptoX](LICENSE.md) относится только к собственному коду проекта. Библиотеки остаются под своими лицензиями, и ни одна из них не требует открывать код CryptoX.

| Что | Лицензия | Что нужно соблюдать |
|---|---|---|
| Крейты Rust, React и большинство остальных библиотек | MIT, Apache-2.0, BSD, ISC и похожие | Прикладывать к готовым сборкам тексты лицензий и имена авторов |
| [Mediabunny](https://github.com/Vanilagy/mediabunny) | [MPL-2.0](https://www.mozilla.org/MPL/2.0/) | Используется без изменений, исходный код лежит по ссылке. Если изменить её файлы, изменённые файлы нужно открыть |
| Шрифты [Inter](https://github.com/rsms/inter) и [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) | [OFL-1.1](https://openfontlicense.org/) | Нельзя продавать шрифты отдельно от программы |

Полный список с версиями: [Cargo.lock](Cargo.lock) и [pnpm-lock.yaml](apps/web/pnpm-lock.yaml).

Новую библиотеку под GPL, AGPL или LGPL без согласия владельца проекта не добавлять: она может потребовать открыть код или запретить продажу.
