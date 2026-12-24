{
  description = "Colab Notebook, Jupyter notebooks in a native Mac app";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      darwin = "aarch64-darwin";
      linux = "x86_64-linux";
    in
    {
      homeModules.default = import ./nix/home-module.nix self;

      overlays.default = final: prev: {
        colab-notebook = final.callPackage ./nix/package.nix { };
        colab-notebook-source = final.callPackage ./nix/app-source.nix { };
        colab-server = final.callPackage ./nix/server.nix { };
        colab-server-source = final.callPackage ./nix/server-source.nix { };
      };

      packages.${darwin} = {
        colab-notebook = nixpkgs.legacyPackages.${darwin}.callPackage ./nix/package.nix { };
        colab-notebook-source = nixpkgs.legacyPackages.${darwin}.callPackage ./nix/app-source.nix { };
        default = self.packages.${darwin}.colab-notebook;
      };

      packages.${linux} = {
        colab-server = nixpkgs.legacyPackages.${linux}.callPackage ./nix/server.nix { };
        colab-server-source = nixpkgs.legacyPackages.${linux}.callPackage ./nix/server-source.nix { };
        default = self.packages.${linux}.colab-server;
      };
    };
}
