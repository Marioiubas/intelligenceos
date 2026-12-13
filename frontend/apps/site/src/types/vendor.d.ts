// Vanta ships UMD bundles without types; three@0.134 ships none either.
declare module "vanta/dist/vanta.net.min" {
  type VantaEffect = { destroy(): void; setOptions(opts: Record<string, unknown>): void; resize(): void };
  const NET: (opts: Record<string, unknown>) => VantaEffect;
  export default NET;
}
declare module "three";
