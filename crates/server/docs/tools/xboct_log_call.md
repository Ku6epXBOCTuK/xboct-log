Run a rare tool by name with its arguments: {tool, args}. Use
xboct_log_tool_description first to learn the exact name and parameters.
Everyday tools do not need this: call them directly with
tools["XBOCT-log"].<name>({...}) in Code Mode. The target tool goes through the
same validation and returns the same result as a direct call; errors carry
structuredContent.error. xboct_log_tool_description and xboct_log_call cannot be
called through this tool.
