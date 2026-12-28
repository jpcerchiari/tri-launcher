import type { Instance, LoaderKind } from "./api";

export const loaderNames: Record<LoaderKind, string> = {
  fabric: "Fabric",
  quilt: "Quilt",
  neoforge: "NeoForge",
  forge: "Forge",
};

export function describe({ version, loader }: Instance) {
  return loader ? `${version}, ${loaderNames[loader.kind]} ${loader.version}` : version;
}
