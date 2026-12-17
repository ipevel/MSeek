import { mount, signal, Text, View } from "nsh";
import { Fixture } from "fixture";
import { Backup, Profiles, Tunnel, SignInFlow } from "mseek";

function App() {
  const status = signal("starting");
  const phase = signal(() => "pending");
  const profile = signal(() => "empty");
  async function run() {
    const path = await Fixture.setup();
    const state = await Tunnel.state();
    const list = await Profiles.view();
    if (state().phase !== "idle" || list().rows.length) throw new Error("unexpected initial state");
    phase.set(() => state().phase);
    profile.set(() => list().rows[0]?.name ?? "empty");
    await Profiles.importFile(path);
    await Tunnel.connect();
    const file = `${path}.backup`;
    await Backup.exportFile(file);
    if ((await Backup.inspectFile(file)).profiles !== 1) throw new Error("missing profile");
    const flow = new SignInFlow();
    try {
      const site = await flow.probe("https://provider.example");
      const step = await flow.signInPassword("user", "sample");
      status.set(`${site.name} ${step.kind} ${step.account}`);
    } finally {
      flow.dispose();
    }
  }
  run().catch(error => status.set(String(error)));
  return <View><Text>{phase()()}</Text><Text>{profile()()}</Text><Text>{status()}</Text></View>;
}

mount(App);
