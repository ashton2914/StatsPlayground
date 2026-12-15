import { useEffect, useRef } from "react";
import * as echarts from "echarts";
import type { EChartsOption } from "echarts";
import { getGraphTheme } from "@/graphCore/theme";
import "@/components/msa/msa.css";

export function MsaChart({ option, title, onPointClick, onLegendSelect, preserveInteraction = false }: {
  option: EChartsOption; title: string;
  preserveInteraction?: boolean;
  onPointClick?: (index: number) => void; onLegendSelect?: (selected: Record<string, boolean>) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const chart = useRef<echarts.ECharts | null>(null);
  const latest = useRef(option);
  latest.current = option;
  const callbacks = useRef({ onPointClick, onLegendSelect });
  callbacks.current = { onPointClick, onLegendSelect };
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const render = () => {
      const theme = getGraphTheme();
      chart.current?.dispose();
      chart.current = echarts.init(element, {
        color: theme.categorical, backgroundColor: "transparent",
        textStyle: { color: theme.fgPrimary },
        categoryAxis: { axisLabel: { color: theme.fgPrimary }, axisLine: { lineStyle: { color: theme.axisLine } } },
        valueAxis: { axisLabel: { color: theme.fgPrimary }, nameTextStyle: { color: theme.fgSecondary }, splitLine: { lineStyle: { color: theme.gridLine } } },
        legend: { textStyle: { color: theme.fgPrimary } },
        tooltip: { backgroundColor: theme.bgCanvas, textStyle: { color: theme.fgPrimary }, borderColor: theme.axisLine },
      });
      chart.current.setOption(latest.current);
      chart.current.on("click", (event) => {
        if (typeof event.dataIndex === "number") callbacks.current.onPointClick?.(event.dataIndex);
      });
      chart.current.on("legendselectchanged", (event: unknown) => {
        if (event && typeof event === "object" && "selected" in event && event.selected && typeof event.selected === "object") {
          const selected = Object.fromEntries(Object.entries(event.selected).filter((entry): entry is [string, boolean] => typeof entry[1] === "boolean"));
          callbacks.current.onLegendSelect?.(selected);
        }
      });
    };
    render();
    const resize = new ResizeObserver(() => chart.current?.resize());
    resize.observe(element);
    const theme = new MutationObserver(render);
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "data-theme"] });
    return () => { resize.disconnect(); theme.disconnect(); chart.current?.dispose(); };
  }, []);
  useEffect(() => { chart.current?.setOption(option, { notMerge: !preserveInteraction }); }, [option, preserveInteraction]);
  return <div ref={ref} className="analysis-msa-chart" role="img" aria-label={title} />;
}
