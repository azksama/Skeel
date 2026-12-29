import fs from "node:fs";
import path from "node:path";
import { createHash, createPrivateKey, createPublicKey, sign, verify } from "node:crypto";
import assert from "node:assert/strict";

const [file, publicKeyFile] = process.argv.slice(2);
const secret = fs.readFileSync(0, "utf8").trim();
const publicKey = createPublicKey({
  format: "jwk",
  key: {
    kty: "OKP",
    crv: "Ed25519",
    x: Buffer.from(fs.readFileSync(publicKeyFile, "utf8").trim(), "hex").toString("base64url"),
  },
});
const bytes = fs.readFileSync(file);
const manifest = JSON.parse(bytes);
const channel = path.basename(file).match(/^releases\.(win(?:-beta)?)\.json$/)?.[1];
assert.ok(channel && manifest.Assets.length);
for (const item of manifest.Assets) {
  assert.equal(item.PackageId, "Skeel");
  assert.match(item.FileName, /^Skeel-[\dA-Za-z.+-]+-(full|delta)\.nupkg$/);
  assert.equal(item.Version.includes("-beta."), channel === "win-beta");
  const data = fs.readFileSync(path.join(path.dirname(file), item.FileName));
  assert.equal(item.Size, data.length);
  assert.equal(item.SHA256.toLowerCase(), createHash("sha256").update(data).digest("hex"));
}
const message = Buffer.concat([Buffer.from("Skeel/" + channel + "/v1\n"), bytes]);
const sig =
  secret === "verify"
    ? fs.readFileSync(file + ".sig")
    : sign(
        null,
        message,
        createPrivateKey({ format: "der", type: "pkcs8", key: Buffer.from(secret, "base64") }),
      );
assert.ok(verify(null, message, publicKey, sig), "Signing key mismatch");
if (secret !== "verify") fs.writeFileSync(file + ".sig", sig);
console.log("Verified " + channel + " feed and " + manifest.Assets.length + " package(s).");
