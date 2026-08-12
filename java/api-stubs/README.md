# Java ME API declarations

These sources provide only the signatures needed to compile the reconstructed
application with a modern JDK. The original game referenced the same platform
packages symbolically; a phone supplied their implementations at runtime.

The stub classes must never be packaged into `stalker-java.jar` or treated as a
Java ME emulator. Runtime implementations remain an external dependency.
