# AGENTS.md: redis-kit

<!-- gen-agents-md v1 managed: begin (regenerate with scripts/gen-agents-md.py) -->
Generated 2026-12-12 from engineering-standards/estate.yml.

**What this is**: Redis client core (RESP2 codec + connection).

| Registry | |
|---|---|
| area | conc |
| status | draft |
| crates.io | unpublished |
| docs tier | k |

**Canon**: validation ladder and invariants live in engineering-standards/
AGENTS.md; fleet rules in ~/.config/opencode/instructions/; key pattern
in the estate-keys skill. Dogfood before writing: `gh search code --owner WyattAu`.
<!-- gen-agents-md v1 managed: end -->

<!-- hand-authored: preserved on regeneration -->
## Hard rules

- No IO in the codec: `resp` is bytes in, values out.
- Parsing is incremental: never assume a whole reply is in one read.
- Integration tests self-skip when Docker/the image is unavailable; they
  retry until the server answers (containers accept TCP before Redis is ready).
<!-- end hand-authored -->
