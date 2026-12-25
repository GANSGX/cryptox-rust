import MCR from "monocart-coverage-reports";
import { inspect, outputDir } from "../../coverage.options.mjs";

export const e2eReport = () =>
  MCR({ ...inspect, outputDir: outputDir("e2e"), reports: ["raw"] });

export default async function writeReport(): Promise<void> {
  await e2eReport().generate();
}
