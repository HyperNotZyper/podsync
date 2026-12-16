import { cancelTask, useApp } from "../../lib/store";
import { Sheet } from "./Sheet";
import { TaskProgress } from "./TaskProgress";

/** The dialog of a write that is running (tags, track order, fixes): progress, time left, Cancel. */
export function TaskSheet() {
  const { task } = useApp();
  if (!task) return null;
  return (
    <Sheet label={task.title}>
      <div className="w-[34rem] max-w-full text-left">
        <h2 className="text-center text-[19px] font-medium tracking-tight">{task.title}</h2>
        <TaskProgress
          name={task.title}
          progress={task.progress}
          cancelling={task.cancelling}
          onCancel={cancelTask}
        />
      </div>
    </Sheet>
  );
}
