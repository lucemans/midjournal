{
  lib,
  rustPlatform,
}:
rustPlatform.buildRustPackage {
  pname = "midjournal";
  version = "0.0.1";

  src = ../cli;
  cargoLock.lockFile = ../cli/Cargo.lock;

  # `today` is the one word command you type many times a day. It is a shim
  # rather than a second binary so the cli stays one program.
  postInstall = ''
    mkdir -p $out/bin
    cat > $out/bin/today <<SHIM
    #!/bin/sh
    exec $out/bin/midjournal today "\$@"
    SHIM
    chmod +x $out/bin/today
  '';

  meta = {
    description = "A journal that opens today's file in one word";
    mainProgram = "midjournal";
    license = lib.licenses.mit;
  };
}
