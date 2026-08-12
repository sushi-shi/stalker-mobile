# N70 semantic mapping

These files bind the named source in `java/src/main/java/` to the Russian Nokia
N70 bytecode:

- `classes.toml` accounts for every original and reviewed auxiliary class;
- `mappings.tiny` records accepted class, field, and method names;
- `literals.toml` explains or ratchets constants in method bodies; and
- `numeric-shape.toml` records reviewed compiler-level numeric differences.

The files are evidence consumed by validators, not Java build inputs.
