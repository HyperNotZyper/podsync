// The release workflow bumps package.json; everything that shows a version follows it.
import pkg from "../../package.json";

export const VERSION: string = pkg.version;
