const TASK_ID = /^[A-Za-z0-9]{1,6}-\d+$/;
const STABLE_ID = /^(?:[A-F0-9]{8}|inbox)-\d+$/i;

export function isTaskId(value: string): boolean {
	return TASK_ID.test(value) || STABLE_ID.test(value);
}
