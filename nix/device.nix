{ config, lib, ... }:
{
  options.services.tapofon.cardRemovalMs = lib.mkOption {
    type = lib.types.ints.between 500 10000;
    default = 1500;
    description = "Continuous confirmed NFC absence before accepting the same card again, in milliseconds.";
  };

  config.environment.etc."tapofon/card-removal-ms".text =
    toString config.services.tapofon.cardRemovalMs + "\n";
}
