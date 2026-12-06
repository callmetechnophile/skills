import { IssueAnalysis, WorkPackage } from '../issue-analyzer/index.js';
import { ActivationReport } from '../skill-activation/index.js';

export interface ExecutionStep {
  step_id: string;
  package_id: string;
  title: string;
  skills: string[];
  parallel_group: number;
}

export interface ExecutionPlan {
  workflow: string;
  agent: string;
  steps: ExecutionStep[];
  max_parallel_tasks: number;
}

export class AgentOrchestrator {
  public plan(
    analysis: IssueAnalysis,
    activation: ActivationReport,
    agent = 'antigravity',
    maxParallelTasks = 4,
  ): ExecutionPlan {
    const activeIds = activation.activated.map((a) => a.id);
    const steps: ExecutionStep[] = analysis.work_packages.map((pkg: WorkPackage, idx: number) => ({
      step_id: `step-${idx + 1}`,
      package_id: pkg.id,
      title: pkg.title,
      skills: activeIds.slice(0, 3),
      parallel_group: analysis.workflow === 'multi-agent' ? 1 : idx + 1,
    }));

    return {
      workflow: analysis.workflow,
      agent,
      steps,
      max_parallel_tasks: maxParallelTasks,
    };
  }
}
