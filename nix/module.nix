self: {
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.programs.midjournal;
in {
  options.programs.midjournal = {
    enable = lib.mkEnableOption "midjournal, a journal that opens today's file in one word";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.midjournal;
      defaultText = lib.literalMD "the `midjournal` package from this flake";
      description = "The package providing `midjournal` and `today`.";
    };

    user = lib.mkOption {
      type = lib.types.str;
      example = "alice";
      description = ''
        Whose journal this is. A system module has no home to read, so this is
        what {option}`programs.midjournal.directory` defaults from.
      '';
    };

    directory = lib.mkOption {
      type = lib.types.str;
      default = "${config.users.users.${cfg.user}.home}/.midjournal";
      defaultText = lib.literalExpression ''"''${home of programs.midjournal.user}/.midjournal"'';
      description = "The journal root. Days live under it as `YYYY/MM/DD/note.md`.";
    };

    rolloverHour = lib.mkOption {
      type = lib.types.ints.between 0 23;
      default = 4;
      description = ''
        When a day starts. At the default, an entry written at 01:00 on a
        Saturday lands on Friday, because that is the day you are still in.
        Set this to 0 for plain calendar days.
      '';
    };

    template = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = lib.literalExpression "./journal-template.md";
      description = ''
        The skeleton a new note is born with. It may use `{{date}}`,
        `{{weekday}}`, `{{week}}`, `{{year}}` and `{{carry}}`. A template with
        no `{{carry}}` carries nothing, which is how carry is switched off.

        Left null, midjournal uses a two line built in template.
      '';
    };

    todo = lib.mkOption {
      type = lib.types.str;
      default = "TODO IN-PROGRESS WAITING | DONE CANCELLED";
      example = "TODO IN-PROGRESS BLOCKED | DONE DROPPED";
      description = ''
        The states an item can be in, written the way org writes a keyword
        sequence. The `|` divides the states that are still work from the ones
        that are not: anything to its left carries into the next day, anything
        to its right stays where you closed it.

        `- [ ]` and `- [x]` are shorthand for the first keyword on each side.
      '';
    };

    github_token.file = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = lib.literalExpression "config.sops.secrets.midjournal_github_token.path";
      description = ''
        Path to a file holding a GitHub token. `midjournal` reads it at the
        moment it makes a request, and nothing else ever reads it.

        This is a {option}`str` rather than a {option}`path` on purpose: a nix
        path literal such as `./token` would be copied into the nix store,
        which is world readable. Point this at a runtime path, such as one
        sops-nix decrypts.

        Left null, `midjournal sync` has nothing to authenticate with and says
        so rather than making an anonymous request.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [cfg.package];

    environment.etc."midjournal.conf".source = (pkgs.formats.toml {}).generate "midjournal.conf" ({
        directory = cfg.directory;
        rollover_hour = cfg.rolloverHour;
        todo = cfg.todo;
      }
      // lib.optionalAttrs (cfg.template != null) {
        template = toString cfg.template;
      }
      // lib.optionalAttrs (cfg.github_token.file != null) {
        github_token.file = cfg.github_token.file;
      });
  };
}
