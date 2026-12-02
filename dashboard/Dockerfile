FROM python:3.12-slim
WORKDIR /srv
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY app.py .
COPY static ./static
ENV SKILLS_REPO=/skills-repo SKILLS_DATA=/data STATIC_DIR=/srv/static CC_PROJECTS=/cc-projects
EXPOSE 8080
CMD ["uvicorn", "app:app", "--host", "0.0.0.0", "--port", "8080"]
