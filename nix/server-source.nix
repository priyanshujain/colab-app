{
  lib,
  callPackage,
}:

callPackage ./libtailscale-rust.nix { } {
  pname = "colab-server";
  cargoBuildFlags = [ "-p" "colab-server" ];

  meta = {
    description = "Colab Notebook server: kernels, MCP and the tailnet endpoint";
    mainProgram = "colab-server";
    platforms = lib.platforms.linux;
  };
}
