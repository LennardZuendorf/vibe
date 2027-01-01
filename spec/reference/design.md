# Writing `design.md`

The optional hub for **look and tone**, for users and agents.

**Holds:** interface rules (interaction, visual language, states) and wording rules. A visual
product may add design tokens as frontmatter.

**Stays out:** architecture ([tech.md](tech.md)); requirements ([contexts.md](contexts.md)); one
feature's screens; adjectives without a rule an agent can check.

## Template

```markdown
---
type: hub
updated: {YYYY-MM-DD}
---

# Design

## Interface

{Rules an agent can apply without guessing.}

## Wording

{Terms, tone, and how errors are phrased.}
```

## Good

```markdown
## Interface

A destructive action names what it removes and asks once.

## Wording

An error says what failed, then what to do. No apology.
```

## Bad

```markdown
## Interface

The interface should feel clean, modern and intuitive.
```

Bad because every design passes it, so it changes nothing an agent does.

## Example — token

Tokens follow the public [`DESIGN.md` format](https://github.com/google-labs-code/design.md).
Keep only the groups you use. Prose says why and when; the tokens hold the values.

```yaml
---
type: hub
updated: 2026-06-06
design_format: google-labs-code/design.md-compatible
colors:
  primary: "#1a1a2e"
  surface: "#ffffff"
typography:
  body:
    fontFamily: "Inter, sans-serif"
    fontSize: 16px
    lineHeight: 1.5
rounded:
  sm: 4px
  md: 8px
spacing:
  sm: 8px
  md: 16px
---
```
