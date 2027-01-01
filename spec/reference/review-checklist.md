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

For independent Spec Review, compare the branch-point and candidate evidence. Read the
working copy and the staged diff separately. A removed or narrowed mapping does not
remove an existing obligation from review. Look for lost exceptions, weakened
requirements, missing scenarios and unclear rule ownership.

Use only operator-attested evidence for authorization. A direct requirement update needs
the original request stating the new behavior. A Strategy rule change needs the proposal
shown to the user, the affected rules and the user's exact reply. A missing, conflicting
or inconclusive decision goes to a human. Report deterministic findings once through
the deterministic check result.

Read deterministic results for each distinct working and staged candidate. Spec Review
reports branch-point plan and design artifacts that retain their exact path, Git mode
and bytes as inherited. The absolute pre-merge check still reports them as errors.

A Strategy review needs affirmative authorization even for wording-only edits. A generic
receipt cannot satisfy Strategy.
