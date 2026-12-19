{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "tapofon";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [ ../src ../protocol ../Cargo.toml ../Cargo.lock ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  doCheck = true;
  meta.mainProgram = "tapofon";
}
