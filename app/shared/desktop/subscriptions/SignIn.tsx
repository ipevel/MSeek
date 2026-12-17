import { cleanup, signal, untracked, View } from "nsh";
import { Badge, Button, Field, Icon, IconButton, Label, metrics, os, Page, RadioList, Row, Section, Segmented, TextField } from "../../../ui/Desktop";
import { Banner } from "../../../ui/DesktopInputs";
import { Avatar, ItemRow, Spinner } from "../../../ui/DesktopItems";
import { SearchField } from "../../../ui/DesktopSearch";
import type { AccountData, Provider } from "../../fixtures/account";
import { useProfile } from "../../home/profiles";
import { accountStore, usable } from "../../state/account";
import { BusinessError } from "../../live";
import { accountStrings, phoneAccountStrings } from "../../strings/account";
import { bilingual } from "../../strings/feedback";
import { planKey, planName, type SubscriptionsUi } from "./controller";
import { statusOf, toneOf, usageOf } from "./Provider";
import { s } from "./strings";

const w = bilingual(accountStrings);
const pa = bilingual(phoneAccountStrings);
type Step = "list" | "manual" | "credentials" | "two" | "choose" | "empty";

const logo = (provider: Provider, size?: number) =>
  <Avatar initial={provider.name.slice(0, 1)} icon={provider.host === "cloud.example" ? "cloud" : undefined} image={provider.logo} size={size} />;

export function SignInPage(props: { ui: SubscriptionsUi; address?: string }) {
  const ui = props.ui;
  const step = signal<Step>("list");
  const trail = signal<Step[]>([]);
  const list = signal<Provider[] | null>(null);
  const failed = signal(false);
  const query = signal("");
  const address = signal(untracked(() => props.address ?? ""));
  const checking = signal(false);
  const addressError = signal("");
  const provider = signal<Provider | null>(null);
  const method = signal<"password" | "emailCode">("password");
  const email = signal("");
  const secret = signal("");
  const reveal = signal(false);
  const busy = signal(false);
  const error = signal("");
  const countdown = signal(0);
  const recovery = signal(false);
  const code = signal("");
  const account = signal<AccountData | null>(null);
  const chosen = signal<string>("");
  let timer: ReturnType<typeof setInterval> | undefined;
  cleanup(() => clearInterval(timer));

  const go = (next: Step) => { trail.update(list => [...list, step()]); step.set(next); error.set(""); };
  const back = () => {
    if (step() === "two") accountStore.cancelChallenge();
    const previous = trail()[trail().length - 1];
    if (!previous) return;
    trail.update(list => list.slice(0, -1));
    step.set(previous);
    error.set("");
  };
  const cancel = () => { accountStore.cancelChallenge(); ui.nav.pop(); };
  function done(result: AccountData) {
    ui.nav.popTo(1);
    ui.feedback.show({ message: s.signedIn(result.provider.name) });
  }
  function signedIn(result: AccountData) {
    account.set(result);
    if (!result.subscriptions.length) { go("empty"); return; }
    if (result.current === null && result.subscriptions.some(usable)) {
      chosen.set(String(result.subscriptions.find(usable)!.id));
      go("choose");
      return;
    }
    done(result);
  }

  async function load() {
    failed.set(false);
    list.set(null);
    try { list.set(await accountStore.listProviders()); }
    catch { failed.set(true); if (step() === "list") go("manual"); }
  }
  const added = (item: Provider) => accountStore.listAccounts().some(entry => entry.provider.host === item.host);
  const shown = () => (list() ?? []).filter(item => `${item.name}${item.host}`.toLowerCase().includes(query().trim().toLowerCase()));
  function start(item: Provider) {
    provider.set(item);
    method.set("password"); secret.set(""); reveal.set(false);
    go("credentials");
  }
  async function verify() {
    if (checking()) return;
    addressError.set("");
    if (!address().trim()) { addressError.set(w.invalid); return; }
    checking.set(true);
    try { start(await accountStore.verifyProvider(address())); }
    catch (failure) { addressError.set((failure as Error).message === "added" ? w.added : failure instanceof BusinessError ? failure.message : w.invalid); }
    finally { checking.set(false); }
  }
  if (untracked(() => address())) { step.set("manual"); void verify(); void load(); } else void load();

  async function send() {
    error.set("");
    try {
      countdown.set(await accountStore.sendCode(provider()!, email().trim()));
      clearInterval(timer);
      timer = setInterval(() => { countdown.update(value => Math.max(0, value - 1)); if (!countdown()) clearInterval(timer); }, 1000);
    } catch (failure) { error.set((failure as Error).message); }
  }
  async function submit() {
    if (busy()) return;
    if (provider()?.mode === "web") { void ui.openLink(); return; }
    busy.set(true);
    error.set("");
    try {
      const result = await accountStore.signIn(provider()!, email().trim(), method(), secret());
      if (!result) { code.set(""); recovery.set(false); go("two"); }
      else signedIn(result);
    } catch (failure) { error.set((failure as Error).message); }
    finally { busy.set(false); }
  }
  async function verifyFactor() {
    if (busy()) return;
    busy.set(true);
    error.set("");
    try { signedIn(await accountStore.verifyFactor(code().trim(), recovery())); }
    catch { error.set(recovery() ? w.badRecovery : w.badCode); }
    finally { busy.set(false); }
  }
  function use() {
    const result = account();
    if (!result) return;
    const plan = result.subscriptions.find(item => String(item.id) === chosen());
    if (plan) {
      accountStore.choose(result.provider.host, plan.id);
      useProfile(planKey(result, plan));
    }
    done(result);
  }
  async function refresh() {
    const result = account();
    if (!result || busy()) return;
    busy.set(true);
    try {
      await accountStore.sync(result.provider.host);
      const fresh = accountStore.listAccounts().find(item => item.provider.host === result.provider.host);
      if (fresh?.subscriptions.length) { trail.update(list => list.slice(0, -1)); signedIn(fresh); }
    } finally { busy.set(false); }
  }

  const locked = () => method() === "password" && accountStore.remainingAttempts() === 0;
  const message = () => ({ badPassword: locked() ? s.tooMany : accountStore.remainingAttempts() !== null ? s.attemptsLeft(w.badPassword, w.attempts(accountStore.remainingAttempts()!)) : w.badPassword,
    badCode: w.badCode, sendFailed: w.sendFailed } as Record<string, string>)[error()] ?? "";
  const title = () => ({ list: w.login, manual: pa.manual, credentials: provider() ? s.signInTitle(provider()!.name) : w.login, two: w.two,
    choose: w.choose, empty: s.emptyAccount })[step()];
  const number = () => ({ list: s.step(1), manual: s.step(1), credentials: s.step(2), two: s.step(3), choose: s.lastStep, empty: s.lastStep })[step()];
  const size = () => os === "macos" ? 34 : 36;

  return <Page title={w.login} parents={[{ label: s.title, onPress: () => ui.nav.popTo(1) }]} id="sign-in-page">
    <View class={os === "windows" ? "w-full self-start" : "w-full self-center"} style={{ maxWidth: 560, gap: metrics.gap }}>
    <View class="flex-row items-end gap-2">
      <Label size="heading" weight="bold" role="header">{title()}</Label>
      <Label size="small" tone="muted">{number()}</Label>
    </View>

    <If when={step() === "list"}>
      <SearchField id="provider-search" label={w.search} clearLabel={s.clearSearch} placeholder={w.search} value={query()} onChange={query.set} />
      <Section list id="provider-list">
        <If when={list()} else={<Row title={w.loading}><Spinner label={w.loading} /></Row>}>
          <Each of={shown()} key={item => item.host}>{item =>
            <ItemRow id={`directory-${item().host}`} title={item().name} lines={[{ text: item().host }]} leading={logo(item(), size())} disabled={added(item())}
              chevron={!added(item())} badges={<If when={added(item())}><Badge label={w.added} /></If>} onPress={() => start(item())} />
          }</Each>
          <If when={!shown().length}><Row title={w.none} /></If>
        </If>
        <ItemRow id="provider-manual" title={pa.manual} leading={<View class="items-center" style={{ width: size() }}><Icon name="pencil" tone="accent" /></View>}
          onPress={() => { address.set(""); addressError.set(""); go("manual"); }} />
      </Section>
      <View class="flex-row items-center gap-1 flex-wrap">
        <Label size="small" tone="muted">{s.noAccount}</Label>
        <Button id="sign-in-link" label={pa.link} variant="ghost" size="small" onPress={() => void ui.openLink()} />
      </View>
    </If>

    <If when={step() === "manual"}>
      <If when={failed()}>
        <Banner id="providers-failed" tone="warn" title={w.failed} action={{ label: w.retry, onPress: () => void load() }} />
      </If>
      <Field label={pa.address} help={s.addressHelp} error={addressError()}>
        <TextField id="provider-address" label={pa.address} placeholder="https://panel.example.com" value={address()} mono invalid={!!addressError()}
          onChange={value => { address.set(value); addressError.set(""); }} onSubmit={() => void verify()} />
      </Field>
      <If when={list() && !failed() && !trail().length}>
        <View class="flex-row"><Button label={s.fromList} variant="ghost" size="small" onPress={() => { step.set("list"); trail.set([]); }} /></View>
      </If>
    </If>

    <If when={step() === "credentials" && provider()}>
      <Section list>
        <ItemRow title={provider()!.name} lines={[{ text: provider()!.host }]} leading={logo(provider()!, size())}
          trailing={<Button label={s.change} variant="ghost" size="small" describe={s.join([s.change, provider()!.name])} onPress={back} />} />
      </Section>
      <If when={provider()!.mode !== "web"} else={<Banner tone="info" title={w.web} />}>
        <Field label={s.method}>
          <View class="flex-row"><Segmented label={s.method} wide value={method()} options={[{ value: "password", label: w.password }, { value: "emailCode", label: pa.emailCode }]}
            onChange={value => { method.set(value); secret.set(""); error.set(""); }} /></View>
        </Field>
        <Field label={w.email} error={error() === "badEmail" ? w.badEmail : undefined} help={method() === "emailCode" && countdown() ? w.sent : undefined}>
          <View class="flex-row items-center gap-2">
            <View class="flex-1"><TextField id="sign-in-email" label={w.email} placeholder="name@example.com" value={email()} invalid={error() === "badEmail"}
              onChange={value => { email.set(value); if (error() === "badEmail") error.set(""); }} onSubmit={() => void submit()} /></View>
            <If when={method() === "emailCode"}>
              <Button id="send-code" label={countdown() ? w.resend : pa.send} caption={countdown() ? s.resendIn(countdown()) : pa.send} disabled={countdown() > 0}
                onPress={() => void send()} />
            </If>
          </View>
        </Field>
        <Field label={method() === "password" ? w.password : w.code} error={message() || undefined}>
          <View class="flex-row items-center gap-2">
            <View class="flex-1"><TextField id="sign-in-secret" label={method() === "password" ? w.password : w.code} value={secret()} masked={method() === "password" && !reveal()}
              invalid={!!message()} mono={method() === "emailCode"} onChange={value => { secret.set(value); if (message()) error.set(""); }} onSubmit={() => void submit()} /></View>
            <If when={method() === "password"}>
              <IconButton id="reveal" label={reveal() ? w.hide : w.show} icon={reveal() ? "eyeOff" : "eye"} selected={reveal()} onPress={() => reveal.update(on => !on)} />
            </If>
          </View>
        </Field>
        <If when={method() === "password"}>
          <View class="flex-row"><Button label={pa.forgot} variant="ghost" size="small" icon="external"
            onPress={() => void accountStore.openProvider(provider()!, "forgot").catch(() => ui.feedback.show({ message: w.openFailed, error: true }))} /></View>
        </If>
      </If>
    </If>

    <If when={step() === "two" && provider()}>
      <Label tone="muted">{s.twoBody(provider()!.name)}</Label>
      <Field label={recovery() ? w.recover : w.code} error={error() || undefined}>
        <TextField id="two-factor-code" label={recovery() ? w.recover : w.code} value={code()} mono invalid={!!error()}
          onChange={value => { code.set(recovery() ? value : value.replace(/\D/g, "").slice(0, 6)); error.set(""); }} onSubmit={() => void verifyFactor()} />
      </Field>
      <View class="flex-row"><Button label={recovery() ? pa.authenticator : pa.recovery} variant="ghost" size="small"
        onPress={() => { recovery.update(on => !on); code.set(""); error.set(""); }} /></View>
    </If>

    <If when={step() === "choose" && account()}>
      <Label tone="muted">{s.chooseNote(account()!.provider.name, account()!.email)}</Label>
      <Section list id="choose-plans">
        <RadioList label={w.choose} value={chosen()} onChange={chosen.set}
          options={account()!.subscriptions.filter(usable).map(plan => ({ value: String(plan.id), label: planName(plan), note: `${statusOf(plan)} · ${usageOf(plan)}` }))} />
        <Each of={account()!.subscriptions.filter(plan => !usable(plan))}>{plan =>
          <ItemRow title={planName(plan())} strong={false} lines={[{ text: usageOf(plan()) }]} disabled badges={<Badge label={statusOf(plan())} tone={toneOf(plan())} />}
            leading={<View style={{ width: os === "macos" ? 16 : 20 }} />} />
        }</Each>
      </Section>
    </If>

    <If when={step() === "empty" && account()}>
      <Label tone="muted">{s.emptyAccountBody(account()!.email, account()!.provider.name)}</Label>
    </If>

    <View class="flex-row items-center gap-2 mt-1">
      <If when={trail().length && step() !== "choose" && step() !== "empty"}><Button id="sign-in-back" label={s.back} icon="chevronLeft" onPress={back} /></If>
      <View class="flex-1" />
      <If when={step() === "choose" || step() === "empty"} else={<Button id="sign-in-cancel" label={w.cancel} onPress={cancel} />}>
        <Button id="sign-in-later" label={w.later} onPress={() => done(account()!)} />
      </If>
      <If when={step() === "manual"}>
        <Button id="verify-provider" label={pa.validate} caption={checking() ? pa.verifying : pa.validate} variant="primary" busy={checking()} onPress={() => void verify()} />
      </If>
      <If when={step() === "credentials"}>
        <Button id="sign-in-submit" label={provider()?.mode === "web" ? pa.link : pa.submit} caption={busy() ? pa.busy : provider()?.mode === "web" ? pa.link : pa.submit}
          variant="primary" busy={busy()} disabled={locked()} onPress={() => void submit()} />
      </If>
      <If when={step() === "two"}>
        <Button id="verify-factor" label={w.verify} variant="primary" busy={busy()} onPress={() => void verifyFactor()} />
      </If>
      <If when={step() === "choose"}>
        <Button id="use-plan" label={w.use} variant="primary" disabled={!chosen()} onPress={use} />
      </If>
      <If when={step() === "empty"}>
        <Button id="refresh-account" label={w.refresh} icon="refresh" variant="primary" busy={busy()} onPress={() => void refresh()} />
      </If>
    </View>
    </View>
  </Page>;
}
