import { computed, Text, View, type JSX } from "nsh";
import { Button as Pressable, DataTable, type DataTableColumn } from "nsh/base";
import { Icon, os } from "./Desktop";
import type { IconName } from "./icons";

export interface TableColumn<Row> {
  key: string;
  title: string;
  width: number;
  grow?: number;
  align?: "start" | "end";
  sortable?: boolean;
  text: (row: Row) => string;
  detail?: (row: Row) => string;
  muted?: boolean;
  numeric?: boolean;
  hidden?: boolean;
}

export interface TableSort { key: string; descending: boolean }

const look = {
  macos: { row: 32, double: 38, header: 28, text: 13, detail: 11, title: 11, pad: 10, lead: 14, radius: 10 },
  windows: { row: 36, double: 44, header: 32, text: 14, detail: 12, title: 12, pad: 10, lead: 12, radius: 8 },
  linux: { row: 40, double: 46, header: 34, text: 14, detail: 12, title: 13, pad: 10, lead: 12, radius: 12 },
}[os];

export function Table<Row>(props: {
  label: string; columns: TableColumn<Row>[]; rows: Row[]; rowKey: (row: Row) => string | number;
  selected: string | number | null; onSelect: (key: string | number | null) => void;
  sort?: TableSort | null; onSort?: (key: string) => void;
  onActivate?: (row: Row, by: "key" | "press") => void;
  onContextMenu?: (row: Row, at: { x: number; y: number }) => void;
  action?: { icon: IconName; label: (row: Row) => string; onPress: (row: Row) => void };
  empty?: JSX.Element;
  id?: string;
}) {
  const double = () => props.columns.some(column => !!column.detail);
  const columns = computed<DataTableColumn[]>(() => [
    ...props.columns.map((column): DataTableColumn => ({
      key: column.key, title: column.title, width: column.width, grow: column.grow, align: column.align ?? "start",
      minWidth: 40, resizable: true, movable: false, hidden: !!column.hidden,
    })),
    ...(props.action ? [{ key: "__action", title: "", width: os === "windows" ? 36 : 32, fixed: "right" as const, selectable: false, resizable: false, movable: false }] : []),
  ]);
  const textlessRows = computed(() => props.rows.map(() => ({})));
  const index = computed(() => props.selected === null ? -1 : props.rows.findIndex(row => props.rowKey(row) === props.selected));
  const at = (row: number) => props.rows[row] as Row | undefined;
  const isSelected = (row: number) => { const item = at(row); return item !== undefined && props.rowKey(item) === props.selected; };
  const fill = os === "macos" ? "bg-primary" : os === "windows" ? "bg-foreground/5" : "bg-foreground/10";

  return <DataTable testID={props.id} accessibilityLabel={props.label} columns={columns()} data={textlessRows()} rowHeight={double() ? look.double : look.row}
    headerHeight={look.header} fontSize={look.text} stripe={os === "macos"} columnSelectable={false} movableColumns={false} loopSelection={false}
    selection={index() >= 0 ? { row: index() } : null}
    onSelectionChange={({ selection }) => {
      const item = selection?.row === undefined || selection?.row === null ? undefined : at(selection.row);
      props.onSelect(item === undefined ? null : props.rowKey(item));
    }}
    onRowPress={({ row, clicks }) => { const item = at(row); if (item !== undefined && clicks === 1) props.onActivate?.(item, "press"); }}
    onRowActivate={({ row }) => { const item = at(row); if (item !== undefined) props.onActivate?.(item, "key"); }}
    onColumnPress={({ column }) => { const def = props.columns[column]; if (def?.sortable) props.onSort?.(def.key); }}
    onContextMenu={({ row, x, y }) => {
      const item = row === undefined || row === null ? undefined : at(row);
      if (item === undefined) return;
      props.onSelect(props.rowKey(item));
      props.onContextMenu?.(item, { x, y });
    }}
    class="flex-1 overflow-hidden bg-card border border-foreground/10" style={{ borderRadius: look.radius }}
    classes={{
      header: os === "macos" ? "border-b border-foreground/10" : "border-b border-foreground/10 bg-foreground/3",
      headerCell: "hover:bg-foreground/5",
      resizeHandle: "bg-transparent hover:bg-foreground/20",
      row: `group ${os === "macos" ? "" : "border-b border-foreground/5"}`,
      rowOdd: "bg-foreground/3", rowHover: "bg-foreground/5", rowSelected: fill, rowActive: "ring-2 ring-inset ring-ring",
      empty: "items-center justify-center",
    }}
    renderHeaderCell={header => {
      const column = props.columns[header.column];
      const sorted = () => props.sort?.key === header.key;
      return <View class="flex-1 flex-row items-center min-w-0 gap-1" classList={{ "justify-end": column?.align === "end" }}
        style={{ paddingLeft: header.column === 0 ? look.lead : look.pad, paddingRight: look.pad }}>
        <Text class={sorted() ? "text-foreground font-semibold" : os === "linux" ? "text-muted-foreground font-semibold" : "text-muted-foreground font-medium"}
          style={{ fontSize: look.title, numberOfLines: 1 }}>{header.title}</Text>
        <If when={sorted()}><Icon name={props.sort?.descending ? "arrowDown" : "arrowUp"} size={11} weight={2.2} /></If>
      </View>;
    }}
    renderCell={cell => {
      if (cell.key === "__action") {
        const action = props.action!;
        const item = () => at(cell.row);
        return <View class="flex-1 items-center justify-center">
          <Pressable accessibilityLabel={item() ? action.label(item()!) : ""} onPress={() => { const row = item(); if (row !== undefined) action.onPress(row); }}
            class="items-center justify-center rounded opacity-0 group-hover:opacity-100 hover:bg-foreground/10 active:bg-foreground/15 focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-ring"
            classList={{ "opacity-100": isSelected(cell.row) }} style={{ width: 24, height: 24 }}>
            <Icon name={action.icon} size={13} tone={isSelected(cell.row) && os === "macos" ? "inverse" : "muted"} />
          </Pressable>
        </View>;
      }
      const column = props.columns[cell.column];
      const item = () => at(cell.row);
      const inverse = () => os === "macos" && isSelected(cell.row);
      const tone = (muted?: boolean) => inverse() ? "text-primary-foreground" : muted ? "text-muted-foreground" : "text-foreground";
      return <View class="flex-1 justify-center min-w-0" style={{ alignItems: column.align === "end" ? "flex-end" : "flex-start", gap: 1,
        paddingLeft: cell.column === 0 ? look.lead : look.pad, paddingRight: look.pad }}>
        <If when={os === "windows" && cell.column === 0 && isSelected(cell.row)}>
          <View class="absolute left-0 rounded-full bg-accent-foreground" style={{ width: 3, height: 16 }} />
        </If>
        <Text class={`${tone(column.muted)} ${column.numeric ? "tabular-nums" : ""}`} style={{ fontSize: column.numeric && os !== "macos" ? look.text - 1 : look.text, numberOfLines: 1 }}>
          {item() ? column.text(item()!) : ""}
        </Text>
        <If when={column.detail}>
          <Text class={tone(true)} style={{ fontSize: look.detail, numberOfLines: 1 }}>{item() ? column.detail!(item()!) : ""}</Text>
        </If>
      </View>;
    }}
    empty={props.empty} />;
}

export function TableSkeleton(props: { label: string; rows?: number }) {
  return <View accessibilityLabel={props.label} class="flex-1 overflow-hidden bg-card border border-foreground/10"
    style={{ borderRadius: look.radius, paddingHorizontal: look.pad, paddingTop: look.header / 2 }}>
    <Each of={Array.from({ length: props.rows ?? 8 }, (_, index) => index)}>{row =>
      <View class="flex-row items-center gap-4" style={{ height: look.row }}>
        <View class="rounded bg-foreground/10" style={{ height: 10, width: 120 + (row() * 37) % 90 }} />
        <View class="flex-1" />
        <View class="rounded bg-foreground/10" style={{ height: 10, width: 64 }} />
        <View class="rounded bg-foreground/10" style={{ height: 10, width: 48 }} />
      </View>
    }</Each>
  </View>;
}
