{
  lib,
  stdenv,
  fetchurl,
  autoPatchelfHook,
}:

let
  release = lib.importJSON ./server.json;
in
stdenv.mkDerivation {
  pname = "colab-server";
  inherit (release) version;

  src = fetchurl {
    url = "https://github.com/priyanshujain/colab-app/releases/download/v${release.version}/colab-server-${release.version}-x86_64-linux";
    inherit (release) hash;
  };

  dontUnpack = true;

  nativeBuildInputs = [ autoPatchelfHook ];
  buildInputs = [ stdenv.cc.cc.lib ];

  installPhase = ''
    runHook preInstall
    install -Dm755 $src $out/bin/colab-server
    runHook postInstall
  '';

  meta = {
    description = "Colab Notebook server: kernels, MCP and the tailnet endpoint";
    homepage = "https://github.com/priyanshujain/colab-app";
    license = lib.licenses.asl20;
    mainProgram = "colab-server";
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [ "x86_64-linux" ];
  };
}
