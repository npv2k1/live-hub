export function Switch({
	checked,
	onChange,
	disabled,
	ariaLabel,
	id,
}: {
	checked: boolean;
	onChange: (next: boolean) => void;
	disabled?: boolean;
	ariaLabel: string;
	id?: string;
}) {
	return (
		<button
			id={id}
			type="button"
			role="switch"
			aria-checked={checked}
			aria-label={ariaLabel}
			disabled={disabled}
			className="apple-switch"
			data-checked={checked}
			onClick={() => onChange(!checked)}
		>
			<span className="apple-switch-knob" />
		</button>
	);
}
