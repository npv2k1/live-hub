import { cva } from "class-variance-authority";
import type { ButtonHTMLAttributes } from "react";
import { cn } from "../../lib/utils";

const variants = cva("button", {
	variants: {
		variant: { primary: "button-primary", secondary: "button-secondary" },
	},
	defaultVariants: { variant: "secondary" },
});

export function Button({
	variant,
	className,
	...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
	variant?: "primary" | "secondary";
}) {
	return (
		<button
			type="button"
			className={cn(variants({ variant }), className)}
			{...props}
		/>
	);
}
