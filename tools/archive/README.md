# Archived tools

This directory retains obsolete tool implementations whose history remains
useful but which no longer belong to an active build, check, or workflow.
Archived files are not compatibility APIs: nothing outside this directory may
import or execute them, and they are excluded from normal test discovery.

The snapshot/delta import and validation scripts supported a checked-in CFR
evidence layer. That layer became redundant once generated decompiler output
moved under ignored `_reference/` and active validators began comparing the
named reconstruction directly with catalogs generated from the original JARs.

The scripts are intentionally absent from the `Justfile` and active test suite.
