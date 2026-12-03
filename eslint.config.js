import js from '@eslint/js';
import globals from 'globals';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  {ignores: ['web/dist/**', 'web/.test/**', 'server/target/**', 'node_modules/**']},
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  ...tseslint.configs.stylisticTypeChecked,
  {
    languageOptions: {
      globals: {...globals.browser},
      parserOptions: {projectService: true, tsconfigRootDir: import.meta.dirname}
    },
    rules: {
      '@typescript-eslint/consistent-type-assertions': ['error', {assertionStyle: 'never'}],
      '@typescript-eslint/no-explicit-any': 'error',
      'no-restricted-properties': ['error', {object: 'element', property: 'innerHTML'}],
      'no-restricted-syntax': [
        'error',
        {selector: "AssignmentExpression[left.property.name='innerHTML']", message: 'Build DOM nodes; the server renders HTML.'},
        {selector: "AssignmentExpression[left.property.name='outerHTML']", message: 'Build DOM nodes; the server renders HTML.'},
        {selector: "CallExpression[callee.property.name='insertAdjacentHTML']", message: 'Build DOM nodes; the server renders HTML.'}
      ]
    }
  }
);
