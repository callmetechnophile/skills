import { TaskComplexity, TaskNormalizer } from "../task-intelligence/index.js";

export interface WorkPackage {
  id: string;
  title: string;
  component: string;
  query: string;
  dependencies: string[];
}

export interface IssueAnalysis {
  outcome: string;
  class: string[];
  complexity: TaskComplexity;
  workflow: "single-agent" | "multi-agent";
  work_packages: WorkPackage[];
}

export class IssueSorter {
  private readonly normalizer = new TaskNormalizer();

  sort(task: string, workflowPref?: string): IssueAnalysis {
    const norm = this.normalizer.normalize(task);
    const useMulti =
      workflowPref === "multi" ||
      (workflowPref !== "single" && (norm.complexity.total_score >= 5 || norm.domains.length >= 3));

    const work_packages: WorkPackage[] = useMulti
      ? norm.domains.map((dom, idx) => ({
          id: `WP-0${idx + 1}`,
          title: `${dom} implementation`,
          component: dom,
          query: `${dom} ${norm.raw}`,
          dependencies: idx === 0 ? [] : [`WP-0${idx}`],
        }))
      : [
          {
            id: "WP-01",
            title: "Primary task execution",
            component: norm.domains[0] || "general",
            query: norm.raw,
            dependencies: [],
          },
        ];

    return {
      outcome: norm.raw,
      class: norm.domains,
      complexity: norm.complexity,
      workflow: useMulti ? "multi-agent" : "single-agent",
      work_packages,
    };
  }
}
