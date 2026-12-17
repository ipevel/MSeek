# Bundled routing template

`template.yaml` is the routing template of [subconv](https://github.com/openweir/subconv)'s rules
branch, shipped with every client as the default plan («分流方案 › 默认») and as the seed of
the template cache, so routing works on first launch and offline. Clients replace it with a
newer one from the rules branch when the branch's manifest checks out; the rule sets it names
(`{rules}/providers/…`) are always downloaded at run time, never bundled.

- `version.json`: the rules branch manifest this copy came from (its version, the date it was
  generated, and the template's size and SHA-256), the floor a client starts from.
- `NOTICE.md`: the branch's attribution, shipped with the template.

## Refreshing

From a checkout of subconv with the `rules` branch fetched:

```sh
git -C ../subconv show origin/rules:template.yaml > resources/routing/template.yaml
git -C ../subconv show origin/rules:NOTICE.md > resources/routing/NOTICE.md
```

then update `version.json` from `origin/rules:manifest.json` (the SHA-256 must match) and
regenerate the UI's view of it:

```sh
go -C core run ./cmd/routingfixture ../resources/routing ../app/shared/fixtures/template.generated.ts
```
