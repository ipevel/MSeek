import { activityTests } from "../shared/desktop/activity/tests";
import { rulesTests } from "../shared/desktop/rules/tests";
import { settingsTests } from "../shared/desktop/settings/tests";
import { subscriptionsTests } from "../shared/desktop/subscriptions/tests";

rulesTests("linux");
activityTests("linux");
subscriptionsTests("linux");
settingsTests("linux");
