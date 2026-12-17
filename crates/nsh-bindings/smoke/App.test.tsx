import { expect, open, test } from "nsh/test";

test("import, connect, observe and sign in", async () => {
  const app = await open("./App.tsx", { network: {
    "GET https://provider.example/site": { body: "Demo" },
    "GET https://provider.example/options": { body: "username" },
    "GET https://provider.example/session": { body: "user@example.com" },
  } });
  await app.waitFor("text:Demo confirm user@example.com");
  expect(app.texts()).toContain("connected");
  expect(app.texts()).toContain("work");
});
