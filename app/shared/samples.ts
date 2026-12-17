import { host } from "nsh";

export const samples = host.params.samples === true
  || (globalThis as { mseekSamples?: boolean }).mseekSamples === true;
