import { useEffect, useRef } from "react";
import * as echarts from "echarts";
import type { EChartsOption } from "echarts";
import "@/components/msa/msa.css";

export function MsaChart({ option, title }: { option: EChartsOption; title: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const chart = useRef<echarts.ECharts | null>(null);
  const latest = useRef(option);
  latest.current = option;
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const render = () => {
      chart.current?.dispose();
      chart.current = echarts.init(element);
      chart.current.setOption(latest.current);
    };
    render();
    const resize = new ResizeObserver(() => chart.current?.resize());
    resize.observe(element);
    const theme = new MutationObserver(render);
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "data-theme"] });
    return () => { resize.disconnect(); theme.disconnect(); chart.current?.dispose(); };
  }, []);
  useEffect(() => { chart.current?.setOption(option, { notMerge: true }); }, [option]);
  return <div ref={ref} className="analysis-msa-chart" role="img" aria-label={title} />;
}
