{
  lib,
  callPackage,
  buildNpmPackage,
  cargo-tauri,
  apple-sdk_26,
  writeText,
}:

let
  ui = buildNpmPackage {
    pname = "colab-notebook-ui";
    version = (lib.importTOML ../Cargo.toml).workspace.package.version;
    src = lib.cleanSource ../ui;
    npmDepsHash = "sha256-ZhwjeHL5rOoaIHx0zXK2aXu+PQ8fr/6HShJamKykfKs=";
    installPhase = ''
      runHook preInstall
      cp -r dist $out
      runHook postInstall
    '';
  };
  prebuiltUi = writeText "prebuilt-ui.json" (builtins.toJSON { build.beforeBuildCommand = ""; });
in
callPackage ./libtailscale-rust.nix { } {
  pname = "colab-notebook";

  nativeBuildInputs = [ cargo-tauri.hook ];
  buildInputs = [ apple-sdk_26 ];
  buildAndTestSubdir = "src-tauri";
  tauriBuildFlags = [
    "--bundles"
    "app"
    "--config"
    "${prebuiltUi}"
  ];
  env.MACOSX_DEPLOYMENT_TARGET = "11.0";

  postPatch = ''
    rm -rf ui/dist
    cp -r ${ui} ui/dist
  '';

  postFixup = ''
    binary="$out/Applications/Colab Notebook.app/Contents/MacOS/colab-app"
    for library in $(otool -L "$binary" | awk '/\/nix\/store\/.*libiconv/ { print $1 }'); do
      install_name_tool -change "$library" /usr/lib/libiconv.2.dylib "$binary"
    done
    if otool -L "$binary" | tail -n +2 | grep /nix/store; then
      echo "the app links Nix libraries, which the hardened runtime refuses to load" >&2
      exit 1
    fi
  '';

  meta = {
    description = "Jupyter notebooks in a native Mac app, built from source";
    platforms = [ "aarch64-darwin" ];
  };
}
