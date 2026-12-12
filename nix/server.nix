{
  lib,
  rustPlatform,
  buildGoModule,
  go,
  cmake,
}:

let
  libtailscaleModules =
    (buildGoModule {
      pname = "libtailscale";
      version = "0";
      src = ../crates/server/libtailscale;
      vendorHash = "sha256-c/Feb6ftVUd4f1ydKfG2PWoGWBZWO4CtK/+AoIfCMEI=";
    }).goModules;
in
rustPlatform.buildRustPackage {
  pname = "colab-server";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;

  src = lib.cleanSource ../.;
  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [ "-p" "colab-server" ];
  doCheck = false;

  nativeBuildInputs = [
    go
    cmake
  ];
  dontUseCmakeConfigure = true;

  preBuild = ''
    cp -r ${libtailscaleModules} crates/server/libtailscale/vendor
    chmod -R u+w crates/server/libtailscale/vendor
    unset AWS_LC_SYS_USE_SYSTEM
    export GOEXPERIMENT=nojsonv2 GOFLAGS=-mod=vendor GOPROXY=off GOCACHE=$TMPDIR/go-cache
  '';

  meta = {
    description = "Colab Notebook server: kernels, MCP and the tailnet endpoint";
    homepage = "https://github.com/priyanshujain/colab-app";
    license = lib.licenses.asl20;
    mainProgram = "colab-server";
    platforms = lib.platforms.linux;
  };
}
