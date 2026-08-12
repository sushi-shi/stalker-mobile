# Reconstructed Java application

This directory is the buildable, semantically named reconstruction of the
Russian Nokia N70 game. The N70 payload is the quality-based transliteration
baseline; it is not claimed to be the newest surviving build.

```text
java/
  src/main/java/   complete named N70 application source
  src/test/java/   behavior, oracle, and cross-build conformance tests
  api-stubs/       compile-time Java ME API declarations
```

The stubs declare the MIDP, LCDUI, RMS, MMAPI, and JSR-184 types supplied by a
Java ME phone. They have no implementation and are compiled on a separate
class path. `java-build` never packages them in the application JAR.

```sh
just java-typecheck
just java-build       # target/java/stalker-java.jar
just java-test
just java-check
```

`java-build` produces a real JVM JAR containing the reconstructed application
classes. The artifact is linkable but is not yet a standalone desktop program
or deployable MIDlet: it still needs a compatible Java ME runtime, the original
resources, CLDC preverification, and MIDlet packaging metadata. Exact bytecode
or JAR identity with the original is a separate reproducibility goal because
the source uses reviewed names and semantic helper types.

Reviewed mappings, build policies, and variant ledgers live under
[`java/reconstruction/`](../java/reconstruction/README.md). Regenerable bytecode
catalogs and decompiler snapshots live under ignored `_reference/`.
