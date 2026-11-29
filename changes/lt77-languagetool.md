### Added
- Grammar: optional LanguageTool service in docker/compose.yml (`--profile grammar`) and a server route, `/api/grammar`, that asks it for a second grammar check (signed-in people only, 20,000 characters, rate-limited, nothing stored). Off unless `STARBASE_LANGUAGETOOL_URL` is set. The apps start using it in a later change.
