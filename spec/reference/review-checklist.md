# Spec review checklist

Answer each line yes or no for the spec change under review. A no is a finding; name the file.

- [ ] Is every added line in the right home ([product](product.md), [contexts](contexts.md), [tech](tech.md), [decisions](decisions.md), [plan](plan.md), [design](design.md), [lessons](../../memory/SKILL.md))?
- [ ] Would an agent act differently without each added line?
- [ ] Is each line something that cannot be read from the code?
- [ ] Is the change free of history, status and backlog?
- [ ] Does every requirement have a SHALL sentence and a scenario?
- [ ] Does each term with two meanings say what it is not?
- [ ] Is every changed or removed requirement or decision named and approved?
- [ ] Are the links and `code:` entries set?
- [ ] Is `vibe spec validate --strict` clean?
