import { createHash, createPublicKey, verify } from "node:crypto";
import { createReadStream, readFileSync } from "node:fs";

const [installer, signatureFile, version] = process.argv.slice(2);
const decode = (text) => Buffer.from(text.trim(), "base64");
const lines = (text) => decode(text).toString("utf8").trimEnd().split(/\r?\n/);
const [, keyLine] = lines(process.env.UPDATER_PUBKEY || "");
const [, signatureLine, trusted, globalLine] = lines(readFileSync(signatureFile, "utf8"));

if (!keyLine || !signatureLine || !trusted?.startsWith("trusted comment: ") || !globalLine) {
  throw new Error("Invalid Tauri updater signature or public key");
}
const key = decode(keyLine);
const record = decode(signatureLine);
const comment = trusted.slice("trusted comment: ".length);
if (
  key.length !== 42 ||
  record.length !== 74 ||
  record.subarray(0, 2).toString("ascii") !== "ED" ||
  !key.subarray(2, 10).equals(record.subarray(2, 10)) ||
  !comment.split("\t").includes("version:" + version)
) {
  throw new Error("Updater signature has an unexpected key, algorithm or version");
}
const publicKey = createPublicKey({
  key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key.subarray(10)]),
  format: "der",
  type: "spki",
});
const hash = createHash("blake2b512");
for await (const bytes of createReadStream(installer)) hash.update(bytes);
const signature = record.subarray(10);
if (
  !verify(null, hash.digest(), publicKey, signature) ||
  !verify(null, Buffer.concat([signature, Buffer.from(comment)]), publicKey, decode(globalLine))
) {
  throw new Error("Updater signature failed verification");
}
console.log("Verified installer bytes and signed updater version.");
