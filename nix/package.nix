{
  lib,
  rustPlatform,
}:
rustPlatform.buildRustPackage {
  pname = "midjournal";
  version = "0.0.1";

  src = ../cli;
  cargoLock.lockFile = ../cli/Cargo.lock;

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
