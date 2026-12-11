{
  lib,
  stdenvNoCC,
  fetchurl,
  _7zz,
}:

let
  release = lib.importJSON ./release.json;
in
stdenvNoCC.mkDerivation {
  pname = "colab-notebook";
  inherit (release) version;

  src = fetchurl {
    url = "https://github.com/priyanshujain/colab-app/releases/download/v${release.version}/Colab-Notebook-${release.version}-aarch64.dmg";
    inherit (release) hash;
  };

  nativeBuildInputs = [ _7zz ];

  # The DMG is APFS, which undmg cannot read. Streams off, or 7-Zip writes xattrs as files and breaks the seal.
  unpackPhase = ''
    runHook preUnpack
    7zz x -snld -sns- $src
    runHook postUnpack
  '';

  dontFixup = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/Applications
    cp -R "Colab Notebook.app" $out/Applications/
    runHook postInstall
  '';

  meta = {
    description = "Jupyter notebooks in a native Mac app, on any kernel";
    homepage = "https://github.com/priyanshujain/colab-app";
    license = lib.licenses.asl20;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [ "aarch64-darwin" ];
  };
}
