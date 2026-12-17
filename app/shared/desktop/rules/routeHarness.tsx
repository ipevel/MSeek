import { mount, View } from "nsh";
import { Button } from "../../../ui/Desktop";
import { macos } from "../../../ui/skins/macos";
import { createDesktop } from "../app";
import { Content } from "../Shell";
import { ruleRoute } from "./index";

function Harness() {
  const app = createDesktop();
  const go = (type: string, value: string) => app.go(1, ruleRoute, JSON.stringify({ type, value }));
  return <View class="flex-1">
    <View class="flex-row gap-2 p-2">
      <Button id="route-domain" label="example.org" onPress={() => go("DOMAIN-SUFFIX", "example.org")} />
      <Button id="route-ip" label="203.0.113.7" onPress={() => go("IP-CIDR", "203.0.113.7")} />
    </View>
    <Content app={app} skin={macos} />
  </View>;
}

mount(Harness);
