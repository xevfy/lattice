## Что меняется

<!-- Коротко: что и зачем. -->

## Чек-лист

- [ ] `cargo test --workspace` проходит
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` чист
- [ ] UI собирается (`cd apps/desktop && npm run build`)
- [ ] Если менялась схема манифеста — обновлены `crates/lattice-core`, `lattice-registry/schema`
      и `SCHEMA.md`, версия схемы пересмотрена
- [ ] Если менялись пути или соглашения — обновлены ADR/ARCHITECTURE

## Связанные задачи

<!-- Ссылки на issues/ADR. -->
