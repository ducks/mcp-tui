#!/usr/bin/env python3
"""Deterministic test fixture, not a production MCP server. No external services."""
import argparse
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

parser = argparse.ArgumentParser()
parser.add_argument('--http', type=int)
parser.add_argument('--call-log')
parser.add_argument('--notification-log')
parser.add_argument('--feedback-delay', type=float, default=1.5)
parser.add_argument('--feedback', action='store_true')
parser.add_argument('--disconnect-after-call', action='store_true')
parser.add_argument('--startup-log')
parser.add_argument('--domain', choices=['library', 'weather'], default='library')
args = parser.parse_args()
if args.startup_log:
    with open(args.startup_log, 'a') as log:
        log.write('started\n')


def tool(name, description, properties, required=()):
    return {'name': name, 'description': description,
            'inputSchema': {'type': 'object', 'properties': properties,
                            'required': list(required), 'additionalProperties': False}}


TOOLS = [
    tool('shelves', 'Browse the example library shelves', {}),
    tool('books', 'Books on a selected shelf', {
        'shelf': {'type': 'string'}, 'q': {'type': 'string'},
        'offset': {'type': 'integer', 'minimum': 0}, 'limit': {'type': 'integer', 'minimum': 1},
        'cursor': {'type': 'string'},
    }, ['shelf']),
    tool('book', 'Read a book discussion', {'book': {'type': 'string'}}, ['book']),
    tool('annotate', 'Write a note (fixture only)', {
        'book': {'type': 'string'}, 'note': {'type': 'string'},
        'options': {'type': 'object', 'properties': {'public': {'type': 'boolean', 'default': False}}},
        'tags': {'type': 'array', 'items': {'type': 'string'}},
        'rating': {'type': ['integer', 'null'], 'minimum': 1, 'maximum': 5},
    }, ['book', 'note']),
] if args.domain == 'library' else [
    tool('forecast', 'Forecast for a city', {'city': {'type': 'string', 'default': 'Portland'},
         'units': {'type': 'string', 'enum': ['celsius', 'fahrenheit'], 'default': 'celsius'},
         'verbose': {'type': 'boolean', 'default': False}}, ['city']),
]


def dispatch(message):
    if 'id' not in message:
        if args.notification_log:
            with open(args.notification_log, 'a') as log:
                log.write(message.get('method', '') + '\n')
        return None
    method = message.get('method')
    params = message.get('params', {})
    if method == 'initialize':
        result = {'protocolVersion': '2025-11-25',
                  'capabilities': {'tools': {}, 'resources': {}, 'prompts': {}},
                  'serverInfo': {'name': 'fixture-' + args.domain, 'version': '1'}}
    elif method == 'tools/list':
        # Exercise cursor-based capability discovery.
        result = {'tools': TOOLS[1:]} if params.get('cursor') == 'next' else {'tools': TOOLS[:1]}
        if len(TOOLS) > 1 and not params.get('cursor'):
            result['nextCursor'] = 'next'
    elif method == 'resources/list':
        result = {'resources': [{'uri': 'fixture://guide', 'name': 'Guide', 'mimeType': 'text/plain'}]}
    elif method == 'resources/templates/list':
        result = {'resourceTemplates': [{'uriTemplate': 'fixture://book/{id}', 'name': 'Book guide'}]}
    elif method == 'resources/read':
        result = {'contents': [{'uri': params['uri'], 'mimeType': 'text/plain', 'text': 'A fixture guide.'}]}
    elif method == 'prompts/list':
        result = {'prompts': [{'name': 'review', 'description': 'Review template, no inference',
                              'arguments': [{'name': 'book', 'required': True}]}]}
    elif method == 'prompts/get':
        result = {'messages': [{'role': 'user', 'content': {'type': 'text', 'text': 'Review ' + params.get('arguments', {}).get('book', '')}}]}
    elif method == 'tools/call':
        name = params['name']
        if args.call_log:
            with open(args.call_log, 'a') as log:
                log.write(name + '\n')
        values = params.get('arguments', {})
        if name == 'shelves':
            data = {'items': [{'key': 'systems', 'label': 'Systems'}, {'key': 'fiction', 'label': 'Fiction'}]}
        elif name == 'books':
            books = [{'book_key': 'b' + str(i + 1), 'title': title, 'shelf': values['shelf'], 'pages': pages}
                     for i, (title, pages) in enumerate([('Small Systems', 120), ('Network Notes', 240),
                                                        ('Async Patterns', 180), ('Reliable Tools', 210)])]
            books = [b for b in books if values.get('q', '').lower() in b['title'].lower()]
            offset = int(values.get('cursor', values.get('offset', 0)))
            limit = values.get('limit', 2)
            data = {'items': books[offset:offset + limit],
                    'next_cursor': str(offset + limit) if offset + limit < len(books) else None}
        elif name == 'book':
            data = {'book_key': values['book'], 'title': 'A discussion about small systems',
                    'body': '# Build something useful\n\nA **small application** can use the same API as an agent.\n\n- Browse records\n- Follow relationships\n- Keep writes explicit\n\n[Project](https://example.com/project)',
                    'comments': [{'author': 'Alex', 'body': 'I like the **keyboard navigation**.', 'upvotes': 3},
                                 {'author': 'Sam', 'body': 'Next up: `search` and pagination.', 'upvotes': 2}]}
        elif name == 'annotate':
            data = {'saved': True, 'book': values['book'], 'note': values['note']}
            data.update({key: values[key] for key in ('options', 'tags') if key in values})
        elif name == 'forecast':
            data = {'city': values['city'], 'temperature': 14, 'units': values.get('units', 'celsius'), 'verbose': values.get('verbose', False)}
        else:
            return {'jsonrpc': '2.0', 'id': message['id'], 'error': {'code': -32601, 'message': 'Unknown tool'}}
        result = {'content': [{'type': 'text', 'text': json.dumps(data)}], 'structuredContent': data, 'isError': False}
    elif method == 'ping':
        result = {}
    else:
        return {'jsonrpc': '2.0', 'id': message['id'], 'error': {'code': -32601, 'message': 'Method not found'}}
    return {'jsonrpc': '2.0', 'id': message['id'], 'result': result}


if args.http is not None:
    class Handler(BaseHTTPRequestHandler):
        protocol_version = 'HTTP/1.1'

        def do_POST(self):
            body = self.rfile.read(int(self.headers.get('Content-Length', '0')))
            response = dispatch(json.loads(body))
            payload = json.dumps(response).encode() if response else b''
            self.send_response(200 if response else 202)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Content-Length', str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def do_GET(self):
            self.send_response(405)
            self.send_header('Content-Length', '0')
            self.end_headers()

        def do_DELETE(self):
            self.send_response(204)
            self.send_header('Content-Length', '0')
            self.end_headers()

        def log_message(self, *unused):
            pass

    server = ThreadingHTTPServer(('127.0.0.1', args.http), Handler)
    print(server.server_port, flush=True)
    server.serve_forever()
else:
    for line in sys.stdin:
        message = json.loads(line)
        if args.feedback and message.get('method') == 'tools/call':
            token = message.get('params', {}).get('_meta', {}).get('progressToken')
            if token is not None:
                for current, text in [('unrelated', 'WRONG REQUEST'), (token, 'Fixture working\x1b[2J')]:
                    print(json.dumps({'jsonrpc': '2.0', 'method': 'notifications/progress',
                                      'params': {'progressToken': current, 'progress': 1, 'total': 2, 'message': text}}), flush=True)
            time.sleep(args.feedback_delay)
        response = dispatch(message)
        if response:
            print(json.dumps(response), flush=True)
            if args.disconnect_after_call and message.get('method') == 'tools/call':
                break
