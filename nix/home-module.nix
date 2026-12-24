self:
{ config, lib, pkgs, ... }:

let
  cfg = config.programs.colab-notebook;
  app = "${config.home.homeDirectory}/Applications/Colab Notebook.app";
in
{
  options.programs.colab-notebook = {
    enable = lib.mkEnableOption "Colab Notebook, installed in ~/Applications";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.colab-notebook;
      defaultText = lib.literalExpression "colab-app.packages.\${system}.colab-notebook";
    };

    signingIdentity = lib.mkOption {
      type = lib.types.str;
      default = "-";
      description = "Keychain identity that signs the app on install. The default signs ad hoc, and macOS asks for keychain access again after every update.";
      example = "Developer ID Application: Jane Doe (ABCDE12345)";
    };

    command = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = "${app}/Contents/MacOS/colab-app";
      description = "The installed executable, such as for `colab-app mcp`.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [ (lib.hm.assertions.assertPlatform "programs.colab-notebook" pkgs lib.platforms.darwin) ];

    home.activation.colabNotebook = lib.hm.dag.entryBetween [ "linkGeneration" ] [ "writeBoundary" ]
      "run ${pkgs.bash}/bin/bash ${./install-app.sh} ${cfg.package} ${lib.escapeShellArg cfg.signingIdentity} ${lib.escapeShellArg app}";
  };
}
