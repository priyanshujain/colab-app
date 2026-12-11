{
  description = "Colab Notebook, Jupyter notebooks in a native Mac app";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      system = "aarch64-darwin";
    in
    {
      overlays.default = final: prev: {
        colab-notebook = final.callPackage ./nix/package.nix { };
      };

      packages.${system} = {
        colab-notebook = nixpkgs.legacyPackages.${system}.callPackage ./nix/package.nix { };
        default = self.packages.${system}.colab-notebook;
      };
    };
}
