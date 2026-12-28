/** esbuild puts the file into the page. */
declare module '*.bin' {
  const bytes: Uint8Array;
  export default bytes;
}
